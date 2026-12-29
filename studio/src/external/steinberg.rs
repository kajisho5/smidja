//! Linux VST3, single-class stereo processors. All COM objects, their
//! vtables and the dynamic library live through the last process call.
use super::*;
use std::{ffi::c_void, mem::zeroed, ptr::null_mut};
use vst3::{
    Class, ComPtr, ComWrapper,
    Steinberg::{Vst::*, *},
};

struct App;
impl Class for App {
    type Interfaces = (IHostApplication,);
}
impl IHostApplicationTrait for App {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() {
            return kInvalidArgument;
        }
        let mut buf = [0; 128];
        for (a, c) in buf.iter_mut().zip("SMIDJA".encode_utf16()) {
            *a = c;
        }
        unsafe { name.write(buf) };
        kResultOk
    }
    unsafe fn createInstance(&self, _: *mut TUID, _: *mut TUID, _: *mut *mut c_void) -> tresult {
        kNotImplemented
    }
}
struct Point(u32, f64);
impl Class for Point {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Point {
    unsafe fn getParameterId(&self) -> u32 {
        self.0
    }
    unsafe fn getPointCount(&self) -> i32 {
        1
    }
    unsafe fn getPoint(&self, i: i32, t: *mut i32, v: *mut f64) -> tresult {
        if i != 0 || t.is_null() || v.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            t.write(0);
            v.write(self.1);
        }
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, _: f64, _: *mut i32) -> tresult {
        kNotImplemented
    }
}
struct Params(Vec<ComPtr<IParamValueQueue>>);
impl Class for Params {
    type Interfaces = (IParameterChanges,);
}
impl IParameterChangesTrait for Params {
    unsafe fn getParameterCount(&self) -> i32 {
        self.0.len() as i32
    }
    unsafe fn getParameterData(&self, i: i32) -> *mut IParamValueQueue {
        self.0.get(i as usize).map_or(null_mut(), ComPtr::as_ptr)
    }
    unsafe fn addParameterData(&self, _: *const u32, _: *mut i32) -> *mut IParamValueQueue {
        null_mut()
    }
}
fn text(s: &[i8]) -> String {
    String::from_utf8_lossy(
        &s.iter()
            .take_while(|&&v| v != 0)
            .map(|v| *v as u8)
            .collect::<Vec<_>>(),
    )
    .into_owned()
}
fn bus(data: &mut [*mut f32; 2]) -> AudioBusBuffers {
    AudioBusBuffers {
        numChannels: 2,
        silenceFlags: 0,
        __field0: AudioBusBuffers__type0 {
            channelBuffers32: data.as_mut_ptr(),
        },
    }
}
// The host application and library outlive this guard. Combined controllers
// share the component's lifetime. A separate controller needs its own pair
// of initialize/terminate calls, even on failed setup or parameter validation.
struct Instance<'a> {
    component: &'a ComPtr<IComponent>,
    separate: Option<ComPtr<IEditController>>,
    connection: Option<(ComPtr<IConnectionPoint>, ComPtr<IConnectionPoint>)>,
    active: bool,
}
impl Instance<'_> {
    fn controller(
        &mut self,
        factory: &ComPtr<IPluginFactory>,
        app: &ComPtr<IHostApplication>,
    ) -> Result<Option<ComPtr<IEditController>>> {
        if let Some(controller) = self.component.cast::<IEditController>() {
            return Ok(Some(controller));
        }
        // SAFETY: the initialized component supplied this class ID. Both
        // interfaces remain strongly referenced until disconnection.
        unsafe {
            let mut cid: TUID = [0; 16];
            if self.component.getControllerClassId(&mut cid) != kResultOk || cid == [0; 16] {
                return Ok(None);
            }
            let mut ptr = null_mut();
            ensure!(
                factory.createInstance(cid.as_ptr(), IEditController_iid.as_ptr(), &mut ptr)
                    == kResultOk,
                "VST3 controller creation failed"
            );
            let control =
                ComPtr::<IEditController>::from_raw(ptr.cast()).context("null VST3 controller")?;
            ensure!(
                control.initialize(app.as_ptr().cast()) == kResultOk,
                "VST3 controller initialization failed"
            );
            self.separate = Some(control.clone());
            if let (Some(a), Some(b)) = (
                self.component.cast::<IConnectionPoint>(),
                control.cast::<IConnectionPoint>(),
            ) {
                ensure!(
                    a.connect(b.as_ptr()) == kResultOk,
                    "VST3 processor connection failed"
                );
                if b.connect(a.as_ptr()) != kResultOk {
                    a.disconnect(b.as_ptr());
                    bail!("VST3 controller connection failed");
                }
                self.connection = Some((a, b));
            }
            Ok(Some(control))
        }
    }
}
impl Drop for Instance<'_> {
    fn drop(&mut self) {
        // SAFETY: all handles still own their COM references and are on the
        // initializing thread. The module exits after this scope.
        unsafe {
            if self.active {
                self.component.setActive(0);
            }
            if let Some((a, b)) = self.connection.take() {
                b.disconnect(a.as_ptr());
                a.disconnect(b.as_ptr());
            }
            if let Some(controller) = self.separate.take() {
                controller.terminate();
            }
            self.component.terminate();
        }
    }
}

pub(super) fn host(
    path: &Path,
    values: BTreeMap<String, f64>,
    io: Option<(&Path, &Path)>,
) -> Result<Profile> {
    let mut binary = path.file_stem().context("missing stem")?.to_os_string();
    binary.push(".so");
    let file = path.join("Contents/x86_64-linux").join(binary);
    // SAFETY: the user explicitly chooses a trusted native bundle. ABI calls use
    // the Steinberg interfaces; all sample planes are distinct and BLOCK-sized.
    unsafe {
        let lib = libloading::os::unix::Library::new(&file)?;
        let handle = lib.into_raw();
        let lib = libloading::os::unix::Library::from_raw(handle);
        if let Ok(entry) =
            lib.get::<unsafe extern "system" fn(*mut c_void) -> bool>(b"ModuleEntry\0")
        {
            ensure!(entry(handle), "VST3 entry failed");
        }
        let result = (|| -> Result<Profile> {
            let get = lib
                .get::<unsafe extern "system" fn() -> *mut IPluginFactory>(b"GetPluginFactory\0")?;
            let factory = ComPtr::from_raw(get()).context("no VST factory")?;
            let mut info = None;
            let count = factory.countClasses();
            ensure!((1..=512).contains(&count), "invalid class count");
            for i in 0..count {
                let mut ci: PClassInfo = zeroed();
                if factory.getClassInfo(i, &mut ci) == kResultOk
                    && text(&ci.category) == "Audio Module Class"
                {
                    ensure!(
                        info.replace(ci).is_none(),
                        "multi-effect bundle not supported"
                    );
                }
            }
            let info = info.context("no audio processor")?;
            let mut ptr = null_mut();
            ensure!(
                factory.createInstance(info.cid.as_ptr(), IComponent_iid.as_ptr(), &mut ptr)
                    == kResultOk,
                "component creation failed"
            );
            let app = ComWrapper::new(App)
                .to_com_ptr::<IHostApplication>()
                .unwrap();
            let c = ComPtr::<IComponent>::from_raw(ptr.cast()).context("null component")?;
            ensure!(
                c.initialize(app.as_ptr().cast()) == kResultOk,
                "VST3 initialization failed"
            );
            let mut instance = Instance {
                component: &c,
                separate: None,
                connection: None,
                active: false,
            };
            let proc = c
                .cast::<IAudioProcessor>()
                .context("missing audio processor")?;
            let mut profile = Profile::new(
                "vst3",
                text(&info.name),
                info.cid
                    .iter()
                    .map(|v| format!("{:02x}", *v as u8))
                    .collect(),
                &file,
                values,
            )?;
            let mut changes = vec![];
            if let Some(controller) = instance.controller(&factory, &app)? {
                let count = controller.getParameterCount();
                ensure!((0..=4096).contains(&count), "invalid parameter count");
                for i in 0..count {
                    let mut param: ParameterInfo = zeroed();
                    ensure!(
                        controller.getParameterInfo(i, &mut param) == kResultOk,
                        "bad parameter"
                    );
                    let title =
                        String::from_utf16_lossy(param.title.split(|v| *v == 0).next().unwrap());
                    profile.controls.push(serde_json::json!({"key":param.id.to_string(),"name":title,"default":param.defaultNormalizedValue}));
                    if let Some(&v) = profile.settings.get(&param.id.to_string()) {
                        ensure!(
                            (0.0..=1.0).contains(&v) && param.flags & 2 == 0,
                            "use writable normalized parameter 0..1"
                        );
                        changes.push(ComWrapper::new(Point(param.id, v)).to_com_ptr().unwrap());
                    }
                }
            }
            ensure!(
                changes.len() == profile.settings.len(),
                "unknown VST3 parameter"
            );
            let params = ComWrapper::new(Params(changes))
                .to_com_ptr::<IParameterChanges>()
                .unwrap();
            let mut left = 3;
            let mut right = 3;
            ensure!(
                c.getBusCount(0, 0) == 1
                    && c.getBusCount(0, 1) == 1
                    && proc.setBusArrangements(&mut left, 1, &mut right, 1) == kResultOk,
                "expected stereo effect"
            );
            for dir in 0..2 {
                ensure!(c.activateBus(0, dir, 0, 1) == kResultOk, "bus unavailable");
            }
            let mut setup = ProcessSetup {
                processMode: 2,
                symbolicSampleSize: 0,
                maxSamplesPerBlock: BLOCK as i32,
                sampleRate: RATE as f64,
            };
            ensure!(
                proc.setupProcessing(&mut setup) == kResultOk && c.setActive(1) == kResultOk,
                "VST3 setup failed"
            );
            instance.active = true;
            profile.latency = proc.getLatencySamples() as usize;
            profile.tail = proc.getTailSamples() as usize;
            if let Some((input, output)) = io {
                proc.setProcessing(1);
                let mut first = true;
                let res = process(input, output, &profile, |x, y, n| {
                    let mut xp = [x[0].as_mut_ptr(), x[1].as_mut_ptr()];
                    let mut yp = [y[0].as_mut_ptr(), y[1].as_mut_ptr()];
                    let mut a = bus(&mut xp);
                    let mut b = bus(&mut yp);
                    let mut data = ProcessData {
                        processMode: 2,
                        numSamples: n as i32,
                        numInputs: 1,
                        numOutputs: 1,
                        inputs: &mut a,
                        outputs: &mut b,
                        inputParameterChanges: if first { params.as_ptr() } else { null_mut() },
                        ..zeroed()
                    };
                    ensure!(proc.process(&mut data) == kResultOk, "VST3 process failed");
                    first = false;
                    Ok(())
                });
                proc.setProcessing(0);
                res?;
            }

            Ok(profile)
        })();
        if let Ok(exit) = lib.get::<unsafe extern "system" fn() -> bool>(b"ModuleExit\0") {
            exit();
        }
        result
    }
}
