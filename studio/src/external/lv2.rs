//! Bind only the Lilv 0 public C ABI. Load the explicit bundle, never the
//! default search path. Only plain audio and scalar control ports are hosted.
use super::*;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    os::unix::ffi::OsStrExt,
    ptr::{null, null_mut},
};
type Ptr = *mut c_void;
type Str = *const c_char;
#[repr(C)]
struct Descriptor {
    uri: Str,
    instantiate: Ptr,
    connect: unsafe extern "C" fn(Ptr, u32, Ptr),
    activate: Option<unsafe extern "C" fn(Ptr)>,
    run: unsafe extern "C" fn(Ptr, u32),
    deactivate: Option<unsafe extern "C" fn(Ptr)>,
    cleanup: unsafe extern "C" fn(Ptr),
    extension: Ptr,
}
#[repr(C)]
struct Instance {
    descriptor: *const Descriptor,
    handle: Ptr,
    private: Ptr,
}
pub(super) fn host(
    path: &Path,
    values: BTreeMap<String, f64>,
    io: Option<(&Path, &Path)>,
) -> Result<Profile> {
    // SAFETY: functions and initial fields of LilvInstance use Lilv's public
    // definitions. The world and loaded library outlive every port/instance.
    unsafe {
        let lib = libloading::Library::new("liblilv-0.so.0").context("install liblilv-0")?;
        macro_rules! api {($name:ident,($($ty:ty),*) $( -> $r:ty)?)=>{
            *lib.get::<unsafe extern "C" fn($($ty),*) $( -> $r)?>(concat!("lilv_",stringify!($name),"\0").as_bytes())?
        }}
        let world = api!(world_new,()->Ptr)();
        ensure!(!world.is_null(), "LV2 world unavailable");
        let bundle = CString::new(format!(
            "{}/",
            path.to_str().context("expected UTF-8 path")?
        ))?;
        let uri = api!(new_file_uri,(Ptr,Str,Str)->Ptr)(world, null(), bundle.as_ptr());
        ensure!(!uri.is_null(), "invalid bundle");
        api!(world_load_bundle, (Ptr, Ptr))(world, uri);
        let list = api!(world_get_all_plugins,(Ptr)->Ptr)(world);
        ensure!(
            !list.is_null() && api!(plugins_size,(Ptr)->u32)(list) == 1,
            "expected one LV2 plugin in bundle"
        );
        let plugin = api!(plugins_get,(Ptr,Ptr)->Ptr)(list, api!(plugins_begin,(Ptr)->Ptr)(list));
        ensure!(!plugin.is_null(), "no LV2 plugin");
        let text = |node: Ptr| -> Result<String> {
            ensure!(!node.is_null(), "missing LV2 metadata");
            let s = api!(node_as_string,(Ptr)->Str)(node);
            ensure!(!s.is_null(), "invalid LV2 metadata");
            Ok(CStr::from_ptr(s).to_string_lossy().into_owned())
        };
        let id = text(api!(plugin_get_uri,(Ptr)->Ptr)(plugin))?;
        let name = text(api!(plugin_get_name,(Ptr)->Ptr)(plugin))?;
        let file_uri = api!(plugin_get_library_uri,(Ptr)->Ptr)(plugin);
        ensure!(!file_uri.is_null(), "missing LV2 binary");
        let filename = api!(file_uri_parse,(Str,*mut Str)->Str)(
            api!(node_as_uri,(Ptr)->Str)(file_uri),
            null_mut(),
        );
        ensure!(!filename.is_null(), "expected local LV2 binary");
        let file = Path::new(std::ffi::OsStr::from_bytes(
            CStr::from_ptr(filename).to_bytes(),
        ))
        .canonicalize()?;
        ensure!(file.starts_with(path), "LV2 binary outside bundle");
        let mut profile = Profile::new("lv2", name, id, &file, values)?;
        let n = api!(plugin_get_num_ports,(Ptr)->u32)(plugin) as usize;
        ensure!((2..=1024).contains(&n), "invalid port count");
        let mut lo = vec![0f32; n];
        let mut hi = lo.clone();
        let mut vals = lo.clone();
        api!(
            plugin_get_port_ranges_float,
            (Ptr, *mut f32, *mut f32, *mut f32)
        )(plugin, lo.as_mut_ptr(), hi.as_mut_ptr(), vals.as_mut_ptr());
        let mut ins = vec![];
        let mut outs = vec![];
        let mut controls = vec![];
        let new_uri = api!(new_uri,(Ptr,Str)->Ptr);
        let input = new_uri(world, c"http://lv2plug.in/ns/lv2core#InputPort".as_ptr());
        let output = new_uri(world, c"http://lv2plug.in/ns/lv2core#OutputPort".as_ptr());
        let audio = new_uri(world, c"http://lv2plug.in/ns/lv2core#AudioPort".as_ptr());
        let scalar = new_uri(world, c"http://lv2plug.in/ns/lv2core#ControlPort".as_ptr());
        let is_a = api!(port_is_a,(Ptr,Ptr,Ptr)->bool);
        let mut used = 0;
        for i in 0..n {
            let port = api!(plugin_get_port_by_index,(Ptr,u32)->Ptr)(plugin, i as u32);
            ensure!(!port.is_null(), "missing LV2 port");
            let incoming = is_a(plugin, port, input);
            ensure!(
                incoming != is_a(plugin, port, output),
                "invalid port direction"
            );
            if is_a(plugin, port, audio) {
                if incoming {
                    ins.push(i as u32);
                } else {
                    outs.push(i as u32);
                }
            } else {
                ensure!(is_a(plugin, port, scalar), "unsupported event or CV port");
                controls.push(i);
                if incoming {
                    let key = text(api!(port_get_symbol,(Ptr,Ptr)->Ptr)(plugin, port))?;
                    profile.controls.push(
                        serde_json::json!({"key":key,"min":lo[i],"max":hi[i],"default":vals[i]}),
                    );
                    if let Some(&v) = profile.settings.get(&key) {
                        vals[i] = v as f32;
                        used += 1;
                        ensure!(
                            (lo[i].is_nan() || vals[i] >= lo[i])
                                && (hi[i].is_nan() || vals[i] <= hi[i]),
                            "control out of range"
                        );
                    }
                    ensure!(vals[i].is_finite(), "set a finite value for {key}");
                } else {
                    vals[i] = 0.;
                }
            }
        }
        ensure!(profile.settings.len() == used, "unknown LV2 control");
        ensure!(
            ins.len() == outs.len() && matches!(ins.len(), 1 | 2),
            "need mono or stereo LV2 effect"
        );
        ensure!(
            !api!(plugin_has_latency,(Ptr)->bool)(plugin),
            "LV2 dynamic latency not supported"
        );
        if let Some((a, b)) = io {
            let mut instances = vec![];
            for _ in 0..2 / ins.len() {
                let instance = api!(plugin_instantiate,(Ptr,f64,*const Ptr)->*mut Instance)(
                    plugin,
                    RATE as f64,
                    null(),
                );
                ensure!(!instance.is_null(), "LV2 instantiation failed");
                instances.push((
                    instance,
                    vals.clone(),
                    Box::new([[0f32; BLOCK]; 2]),
                    Box::new([[0f32; BLOCK]; 2]),
                ));
            }
            for (p, val, x, y) in &mut instances {
                let desc = &*(**p).descriptor;
                let h = (**p).handle;
                for &i in &controls {
                    (desc.connect)(h, i as u32, (&mut val[i] as *mut f32).cast());
                }
                for i in 0..ins.len() {
                    (desc.connect)(h, ins[i], x[i].as_mut_ptr().cast());
                    (desc.connect)(h, outs[i], y[i].as_mut_ptr().cast());
                }
                if let Some(f) = desc.activate {
                    f(h);
                }
            }
            process(a, b, &profile, |src, dst, count| {
                for (k, (p, _, x, y)) in instances.iter_mut().enumerate() {
                    let first = k * ins.len();
                    let range = first..first + ins.len();
                    x[..ins.len()].copy_from_slice(&src[range.clone()]);
                    ((*(**p).descriptor).run)((**p).handle, count as u32);
                    dst[range].copy_from_slice(&y[..ins.len()]);
                }
                Ok(())
            })?;
            for (p, _controls, _x, _y) in instances {
                if let Some(f) = (*(*p).descriptor).deactivate {
                    f((*p).handle);
                }
                api!(instance_free, (*mut Instance))(p);
            }
        }
        // Worker exits after a single request. Lilv owns the bundle data.
        api!(world_free, (Ptr))(world);
        Ok(profile)
    }
}
