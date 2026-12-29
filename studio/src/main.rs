mod audio;
mod automation;
#[cfg(feature = "desktop")]
mod desktop;
mod disk;
mod external;
mod host;
mod insert;
mod library;
#[cfg(feature = "desktop")]
mod live;
mod media;
mod midi;
mod mix;
#[cfg(feature = "desktop")]
mod monitor;
#[cfg(feature = "desktop")]
mod playback;
mod project;
mod proof;
mod record;
mod release;
mod rpp;
mod share;
mod study;
mod take;
use anyhow::{Result, bail, ensure};
use project::Project;
use std::{env, fs::File, path::Path};

const HELP: &str = "SMIDJA • Linux • 48 kHz
  smidja --version | doctor | bug-report NEW.md
  smidja update-verify RELEASE.json RELEASE.json.sig TRUSTED.pub DOWNLOADED_PACKAGE
  smidja update-check RELEASE.json [DOWNLOADED.deb|DOWNLOADED.tar.gz]
  smidja start [TRUSTED.clap ...]  (desktop, new sessions in ~/Music/SMIDJA)
  smidja welcome-snapshot|sessions-snapshot NEW.png  (desktop)
  smidja fx-probe TRUSTED.vst3|TRUSTED.lv2
  smidja fx-replay MIX.json COPY.json TRACK BUNDLE [TRUSTED.clap ...]
  smidja fx-print MIX.json COPY.json TRACK BUNDLE [KEY=VALUE ...] [-- TRUSTED.clap ...]
  smidja mix-route MIX.json COPY.json bus NEW_NAME TRACK ... | aux NEW_NAME FROM GAIN
  smidja mix-route MIX.json COPY.json tap FROM BUS pre|post
  smidja mix-route MIX.json COPY.json output FROM BUS | send FROM BUS GAIN|remove | dissolve BUS | remove-aux BUS
  smidja cues MIX.json
  smidja mix-cue MIX.json COPY.json marker FRAME NAME | region START END NAME
  smidja mix-cue MIX.json COPY.json rename marker|region ID NAME | delete marker|region ID
  smidja mix-cue MIX.json COPY.json move marker ID FRAME | move region ID START END
  smidja render-stems MIX.json NEW_DIR [TRUSTED.clap ...]
  smidja render-matrix MIX.json NEW_DIR JOBS.json [TRUSTED.clap ...]
  smidja render-regions MIX.json NEW_DIR [TRUSTED.clap ...]
  smidja take-check INPUT.wav
  smidja sessions DIRECTORY | recover-session CHECKPOINT.json|Mic-partial-*.wav
  smidja recover-mic Mic-partial-*.wav NEW.wav
  smidja record-retry PIPEWIRE_TARGET NEW_DIR FRAMES ATTEMPTS
  smidja record-long PIPEWIRE_TARGET NEW_DIR SECONDS
  smidja long-check DIR [PULSE_INTERVAL_FRAMES THRESHOLD [stereo]]
  smidja long-extract DIR OUT.wav START_FRAME END_FRAME
  smidja disk-extract SOURCE OUT.wav START_FRAME END_FRAME [TRUSTED.clap ...]
  smidja screen-video SCREEN_DIR OUT.mkv   (desktop)
  smidja disk-play SOURCE [START_FRAME [END_FRAME]] [TRUSTED.clap ...]   (desktop)
  smidja disk WAV_OR_TAKE_DIR [TRUSTED.clap ...]   (desktop)
  smidja disk-snapshot WAV_OR_TAKE_DIR OUT.png   (desktop)
  smidja record PIPEWIRE_TARGET TAKE_DIR FRAMES
  smidja latency-auto    (desktop, connect output to input first)
  smidja calibration-pulse OUT.wav
  smidja calibrate REFERENCE.wav RETURN_TAKE PROFILE.json
  smidja align-recording TAKE_DIR PROFILE.json NEW_TAKE_DIR
  smidja loudness INPUT.wav
  smidja media-engines
  smidja media-gain ENGINE IN.wav TAKE_DIR START END AMPLITUDE
  smidja media-replay ENGINE IN.wav OLD_TAKE_DIR NEW_TAKE_DIR
  smidja new DIR TRUSTED.clap IN.wav [MORE.wav ...]
  smidja mix-preview MIX.json NODE START END NEW_DIR STEPS.json [TRUSTED.clap ...]
  smidja mix-mcp MIX.json NODE START END NEW_DIR [TRUSTED.clap ...]
  smidja mix-apply|mix-revert MIX.json mix.patch.json COPY.json
  smidja mix-proof MIX.json NEW.json REFERENCE.json|- [TRUSTED.clap ...]
  smidja rpp-print MIX.json NEW_DIR [TRUSTED.clap ...]
  smidja rpp-export MIX.json OUT.rpp
  smidja rpp-import INPUT.rpp NEW.json
  smidja share-plan MIX.json NEW-PERMISSIONS.json
  smidja share-guide MIX.json NEW_SITE.zip [TRUSTED.clap ...]
  smidja share-web MIX.json PERMISSIONS.json NEW_SITE.zip [TRUSTED.clap ...]
  smidja share-check SITE.zip EXPECTED_SHA256
  smidja share MIX.json PERMISSIONS.json NEW_DIR [TRUSTED.clap ...]
  smidja video-track MIX.json OUT.mkv MOVIE.mkv CUTS.json [TRUSTED.clap ...]
  smidja video MIX.json OUT.mkv landscape|portrait CAPTIONS.srt|- [TRUSTED.clap ...]
  smidja to-disk MIX.json COPY.json
  smidja practice MIX.json NODE FIRST_BAR LAST_BAR NEW_DIR MEMO
  smidja score-scan PAGE.png|SCORE.pdf PAGE_NUMBER NEW_DIR
  smidja score-import DRAFT.json APPROVED.json NEW.json
  smidja score-recipe MIX.json NODE FIRST_BAR LAST_BAR NEW_DIR RECIPE.json
  smidja score-preview MIX.json NODE FIRST_BAR LAST_BAR NEW_DIR OP ARG ...
  smidja score-mcp MIX.json NODE FIRST_BAR LAST_BAR NEW_DIR [--audio] [--drafts]
  smidja score-extension MIX.json NODE FIRST LAST NEW_DIR DRAFT.json|INSTALLED_DIR ID
  smidja extension-enable TRIAL_DIR INSTALLED_DIR ID selection.velocity
  smidja extension-remove INSTALLED_DIR ID
  smidja score-apply|score-revert MIX.json PATCH.json COPY.json
  smidja session-disk NEW.json WAV_OR_TAKE_DIR_OR_MIDI_OR_SCORE ...
  smidja session NEW.json INPUT.wav|INPUT.mid|INPUT.musicxml|INPUT.mxl [MORE ...]
  smidja midi-overdub MIX.json COPY.json NODE INPUT.mid
  smidja mix-lanes MIX.json COPY.json TRACK add TAKE ... | use LANE | comp LANE START END | remove LANE
  smidja mix-follow MIX.json COPY.json TRACK on|off
  smidja mix-tempo MIX.json COPY.json TICK BPM|remove
  smidja musicxml-import INPUT.musicxml|INPUT.mxl NEW.json
  smidja midi-inputs  (desktop)
  smidja bank-info|bank-install BANK.sf2|BANK.sf3|INSTRUMENT.sfz
  smidja bank-assign MIX.json COPY.json NODE|--all BANK|builtin
  smidja bank-render INPUT.mid BANK NEW.wav
  smidja bank-stems INPUT.mid BANK NEW_DIR port|channel
  smidja sf2-info BANK.sf2
  smidja sf2-install BANK.sf2
  smidja sf2-assign MIX.json COPY.json NODE|--all BANK.sf2|builtin
  smidja sf2-render INPUT.mid BANK.sf2 NEW.wav
  smidja midi-edit MIX.json COPY.json NODE pedal|bend|program|bank|bank-lsb TICK CHANNEL VALUE | remove-control INDEX
  smidja midi-edit MIX.json COPY.json NODE port NUMBER
  smidja midi-new NEW.json NAME
  smidja midi-add MIX.json COPY.json NAME
  smidja midi-import MIX.json COPY.json INPUT.mid
  smidja midi-edit MIX.json COPY.json NODE add START LENGTH KEY VELOCITY | set INDEX START LENGTH KEY VELOCITY
  smidja midi-edit MIX.json COPY.json NODE delete INDEX | length TICKS | voice keys|bass|pad
  smidja midi-edit MIX.json COPY.json NODE quantize | transpose SEMITONES
  smidja midi-export MIX.json OUT.mid
  smidja mix-items MIX.json COPY.json place|insert|replace TRACK INPUT.wav FRAME
  smidja mix-freeze MIX.json COPY.json TRACK [TRUSTED.clap ...]
  smidja mix-thaw MIX.json COPY.json TRACK
  smidja mix-items MIX.json COPY.json choose TAKE
  smidja mix-relink MIX.json [BACKUP_DIR]
  smidja mix-items MIX.json COPY.json glue TRACK FIRST_ITEM LAST_ITEM
  smidja mix-items MIX.json COPY.json stretch TRACK ITEM OUTPUT_FRAMES SEMITONES
  smidja mix-items MIX.json COPY.json comp TARGET TAKE START END
  smidja mix-items MIX.json COPY.json move|copy TRACK:ITEM,... SIGNED_FRAMES
  smidja mix-items MIX.json COPY.json delete|reverse TRACK:ITEM,... | mute TRACK:ITEM,... on|off | gain TRACK:ITEM,... AMPLITUDE
  smidja mix-edit MIX.json COPY.json NODE split|move CLIP FRAME | trim CLIP START END
  smidja mix-edit MIX.json COPY.json NODE ripple-delete CLIP | slip CLIP SIGNED_FRAMES | insert-gap CLIP FRAMES
  smidja mix-edit MIX.json COPY.json NODE duplicate|delete CLIP | reset | mute on|off | pan -1..1
  smidja mix-edit MIX.json COPY.json NODE reverse CLIP | gain CLIP AMPLITUDE | item-mute CLIP on|off
  smidja mix-edit MIX.json COPY.json NODE fade CLIP IN_FRAMES OUT_FRAMES | crossfade CLIP FRAMES
  smidja mix-grid MIX.json COPY.json BPM BEATS/UNIT SNAP(0|1|2|4)
  smidja mix-new MIX.json TRACK [TRACK ...]
  smidja mix-chain MIX.json COPY.json NODE add TRUSTED.clap [CONTROL VALUE ...]
  smidja mix-chain MIX.json COPY.json NODE set SLOT TRUSTED.clap [CONTROL VALUE ...]
  smidja mix-chain MIX.json COPY.json NODE move FROM TO | bypass SLOT on|off | remove SLOT | clear
  smidja mix-insert MIX.json COPY.json NODE TRUSTED.clap|original [CONTROL VALUE ...]
  smidja mix-auto MIX.json COPY.json NODE trim|SLOT.control set FRAME VALUE | remove FRAME | clear
  smidja mix-level MIX.json COPY.json NODE AMPLITUDE
  smidja mix MIX.json OUT.wav [TRUSTED.clap ...]
  smidja seek-check MIX.json FRAME [TRUSTED.clap ...]  (desktop)
  smidja live-mix MIX.json OUT.wav|- [TRUSTED.clap ...]  (desktop)
  smidja live DIR TRUSTED.clap [REVISION [CAPTURE.wav]]  (desktop)
  smidja studio [MIX.json|INPUT.wav|--new [TRUSTED.clap ...]]  (build with --features desktop)
  smidja snapshot MIX.json Timeline|Lanes[:NODE]|Shortcuts(disk)|Console|Piano[:NODE]|Wire|FX[:NODE[:SLOT[:trim|CONTROL]]] OUT.png [TRUSTED.clap ...]  (desktop)
  smidja info DIR
  smidja gain DIR PARENT TRUSTED.clap DB
  smidja param DIR PARENT TRUSTED.clap drive|tone|shape|mix|output VALUE
  smidja replace DIR PARENT TRUSTED.clap CLIP IN.wav [EXTRA_FRAMES]
  smidja restore DIR PARENT REVISION
  smidja render DIR TRUSTED.clap OUT.wav [REVISION [BLOCK [START END]]]
  smidja review BEFORE.wav AFTER.wav START END NEW_DIR
  smidja decide REVIEW_DIR accept|reject REASON
  smidja compare BEFORE.wav AFTER.wav [ALLOWED_START ALLOWED_END]
PARENT must match the current revision. Supply only trusted local native plug-ins.";
fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["--version" | "-V"] => println!("SMIDJA {}", release::VERSION),
        ["sf2-install" | "bank-install", bank] => {
            println!("{}", midi::soundfont::install(Path::new(bank))?)
        }
        ["sf2-assign" | "bank-assign", source, dest, id, bank] => {
            let path = Path::new(source);
            let m = mix::Mix::read(path)?;
            let mut next = m.clone();
            midi::soundfont::assign(&mut next, id, bank)?;
            m.save_copy(path, Path::new(dest), &next)?;
        }
        ["bank-stems", input, bank, dest, mode] => {
            midi::soundfont::stems(Path::new(input), Path::new(bank), Path::new(dest), mode)?
        }
        ["sf2-info" | "bank-info", bank] => midi::soundfont::info(Path::new(bank))?,
        ["sf2-render" | "bank-render", input, bank, out] => {
            midi::soundfont::render(Path::new(input), Path::new(bank), Path::new(out))?
        }
        ["doctor"] => println!("{}", serde_json::to_string_pretty(&release::diagnostics())?),
        ["bug-report", out] => release::report(Path::new(out))?,
        ["update-verify", manifest, signature, key, package] => {
            println!(
                "{}",
                release::verify(
                    Path::new(manifest),
                    Path::new(signature),
                    Path::new(key),
                    Path::new(package)
                )?
            );
        }
        ["update-check", manifest, rest @ ..] if rest.len() <= 1 => {
            println!(
                "{}",
                release::check(Path::new(manifest), rest.first().map(Path::new))?
            );
        }
        #[cfg(feature = "desktop")]
        ["start", plugins @ ..] => desktop::capture::home(plugins)?,
        #[cfg(feature = "desktop")]
        ["sessions-snapshot", out] => desktop::sessions_snapshot(Path::new(out))?,
        #[cfg(feature = "desktop")]
        ["welcome-snapshot", out] => desktop::welcome_snapshot(Path::new(out))?,
        ["--external-worker", path, settings @ ..] => external::worker(Path::new(path), settings)?,
        ["fx-replay", src, dest, id, bundle, plugins @ ..] => {
            let path = Path::new(src);
            mix::Mix::read(path)?.replay_fx(
                path,
                Path::new(dest),
                id,
                Path::new(bundle),
                plugins,
            )?
        }
        ["fx-print", src, dest, id, bundle, args @ ..] => {
            let p = Path::new(src);
            mix::Mix::read(p)?.print_fx(p, Path::new(dest), id, Path::new(bundle), args)?
        }
        ["fx-probe", path] => {
            let tmp = tempfile::tempdir()?;
            println!(
                "{}",
                serde_json::to_string_pretty(&external::launch(Path::new(path), tmp.path(), &[])?)?
            );
        }
        #[cfg(feature = "desktop")]
        [] | ["studio"] => desktop::capture::launch(None, &[])?,
        #[cfg(not(feature = "desktop"))]
        [] => println!("{HELP}"),
        ["--velocity-worker"] => study::extension::worker()?,
        ["mix-route", src, dest, args @ ..] => {
            let path = Path::new(src);
            let base = mix::Mix::read(path)?;
            let mut next = base.clone();
            next.route(args)?;
            base.save_copy(path, Path::new(dest), &next)?;
        }
        ["cues", path] => println!(
            "{}",
            serde_json::to_string_pretty(&mix::Mix::read(Path::new(path))?.cues)?
        ),
        ["mix-cue", path, out, args @ ..] => {
            mix::Mix::read(Path::new(path))?.cue_edit(Path::new(path), Path::new(out), args)?
        }
        ["render-stems", path, out, plugins @ ..] => {
            mix::Mix::read(Path::new(path))?.stems(Path::new(path), Path::new(out), plugins)?
        }
        ["render-matrix", path, out, jobs, plugins @ ..] => mix::Mix::read(Path::new(path))?
            .matrix(Path::new(path), Path::new(out), Path::new(jobs), plugins)?,
        ["render-regions", path, out, plugins @ ..] => {
            mix::Mix::read(Path::new(path))?.regions(Path::new(path), Path::new(out), plugins)?
        }
        ["take-check", path] => println!("{}", record::meter::inspect(Path::new(path))?.stats()),
        ["sessions", dir] => println!(
            "{}",
            serde_json::to_string_pretty(&library::scan(Path::new(dir))?)?
        ),
        ["recover-session", path] => {
            println!("Saved {}", library::rescue(Path::new(path))?.display())
        }
        ["recover-mic", src, out] => record::meter::recover(Path::new(src), Path::new(out))?,
        ["--help"] | ["help"] => println!("{HELP}"),
        #[cfg(feature = "desktop")]
        ["screen-video", folder, out] => {
            desktop::stream::screen::render(Path::new(folder), Path::new(out))?
        }
        #[cfg(feature = "desktop")]
        ["latency-auto"] => desktop::latency::calibrate()?,
        ["calibration-pulse", out] => record::alignment::pulse(Path::new(out))?,
        ["calibrate", reference, recorded, out] => {
            record::alignment::calibrate(Path::new(reference), Path::new(recorded), Path::new(out))?
        }
        ["align-recording", dir, profile, out] => {
            record::alignment::align(Path::new(dir), Path::new(profile), Path::new(out))?
        }
        ["record-retry", target, dir, frames, attempts] => {
            record::retry::run(target, Path::new(dir), frames.parse()?, attempts.parse()?)?
        }
        ["record-long", target, dir, seconds] => {
            record::long::record(target, Path::new(dir), seconds.parse()?)?
        }
        ["long-check", dir] => record::long::check(Path::new(dir), None)?,
        ["long-check", dir, period, threshold, rest @ ..] if matches!(rest, [] | ["stereo"]) => {
            record::long::check(
                Path::new(dir),
                Some(record::long::Probe {
                    period: period.parse()?,
                    threshold: threshold.parse()?,
                    stereo: !rest.is_empty(),
                }),
            )?
        }
        #[cfg(feature = "desktop")]
        ["disk", file, plugins @ ..] => desktop::capture::disk(Path::new(file), plugins)?,
        #[cfg(feature = "desktop")]
        ["disk-snapshot", file, out] => desktop::stream::snapshot(Path::new(file), Path::new(out))?,
        #[cfg(feature = "desktop")]
        ["disk-play", file, args @ ..] => {
            let first_plugin = args
                .iter()
                .position(|p| p.ends_with(".clap"))
                .unwrap_or(args.len());
            let (range, plugins) = args.split_at(first_plugin);
            ensure!(range.len() <= 2, "expected start and end in frames");
            desktop::stream::play(
                Path::new(file),
                range.first().map(|s| s.parse()).transpose()?.unwrap_or(0),
                range.get(1).map(|s| s.parse()).transpose()?,
                plugins,
            )?
        }
        ["disk-extract", path, out, start, end, plugins @ ..] => disk::extract(
            Path::new(path),
            Path::new(out),
            start.parse()?,
            end.parse()?,
            plugins,
        )?,
        ["long-extract", dir, file, start, end] => record::long::extract(
            Path::new(dir),
            Path::new(file),
            start.parse()?,
            end.parse()?,
        )?,
        ["record", target, dir, frames] => record::record(target, Path::new(dir), frames.parse()?)?,
        ["loudness", input] => media::loudness(Path::new(input))?,
        ["media-engines"] => media::list()?,
        ["media-gain", engine, input, out, start, end, gain] => media::edit(
            engine,
            Path::new(input),
            Path::new(out),
            media::Gain {
                start: start.parse()?,
                end: end.parse()?,
                amplitude: gain.parse()?,
            },
        )?,
        ["media-replay", engine, input, old, out] => {
            media::replay(engine, Path::new(input), Path::new(old), Path::new(out))?
        }
        ["new", dir, plugin, files @ ..] => {
            let paths: Vec<_> = files.iter().map(Path::new).collect();
            Project::create(Path::new(dir), Path::new(plugin), &paths)?;
            println!("revision 0");
        }
        #[cfg(feature = "desktop")]
        ["seek-check", path, frame, plugins @ ..] => {
            mix::graph::check_seek(Path::new(path), frame.parse()?, plugins)?
        }
        #[cfg(feature = "desktop")]
        ["live-mix", path, out, plugins @ ..] => live::play_mix(
            Path::new(path),
            plugins,
            (*out != "-").then(|| Path::new(out)),
        )?,
        #[cfg(feature = "desktop")]
        ["live", dir, plugin, options @ ..] if options.len() <= 2 => {
            let dir = Path::new(dir);
            let p = Project::read(dir)?;
            let rev = options
                .first()
                .map(|r| r.parse())
                .transpose()?
                .unwrap_or(p.head());
            let (input, effect) = p.live_input(dir, Path::new(plugin), rev, None, false)?;
            live::play(input, effect, options.get(1).map(Path::new))?;
        }
        #[cfg(feature = "desktop")]
        ["snapshot", path, view, out, plugins @ ..] => {
            let path = Path::new(path);
            let m = mix::Mix::read(path)?;
            if m.on_disk() {
                return desktop::stream::tracks::snapshot(path, &m, Path::new(out), view, plugins);
            }
            let player = playback::Player::new(&m, m.render(path, plugins)?);
            desktop::snapshot(path, &m, &player, view, Path::new(out))?;
        }
        #[cfg(feature = "desktop")]
        ["studio", "--new", plugins @ ..] => desktop::capture::launch(None, plugins)?,
        #[cfg(feature = "desktop")]
        ["studio", file, plugins @ ..] => desktop::capture::launch(Some(file), plugins)?,
        ["mix-auto", source, dest, id, target, args @ ..] => {
            let path = Path::new(source);
            let mut op = vec!["auto", *target];
            op.extend_from_slice(args);
            mix::Mix::read(path)?.edit_chain(path, Path::new(dest), id, &op)?;
        }
        ["mix-chain", source, dest, id, args @ ..] => {
            let path = Path::new(source);
            mix::Mix::read(path)?.edit_chain(path, Path::new(dest), id, args)?;
        }
        ["mix-insert", source, dest, id, plugin, params @ ..] => {
            let path = Path::new(source);
            let mut edit = vec!["set", "1", *plugin];
            edit.extend_from_slice(params);
            mix::Mix::read(path)?.edit_chain(path, Path::new(dest), id, &edit)?;
        }
        ["mix-level", path, dest, node, value] => {
            let path = Path::new(path);
            let m = mix::Mix::read(path)?;
            let mut levels = m.levels();
            let i = m
                .nodes
                .iter()
                .position(|n| n.id == *node)
                .ok_or_else(|| anyhow::anyhow!("unknown node"))?;
            levels[i] = value.parse()?;
            m.save_levels(path, Path::new(dest), &levels)?;
        }
        #[cfg(feature = "desktop")]
        ["midi-inputs"] => {
            for device in midi::input::devices()? {
                println!("{}", device.display());
            }
        }
        ["midi-overdub", src, dest, id, file] => {
            let path = Path::new(src);
            let m = mix::Mix::read(path)?;
            let mut next = m.clone();
            next.overdub_file(id, Path::new(file))?;
            m.save_copy(path, Path::new(dest), &next)?;
        }
        ["mix-lanes", src, dest, id, args @ ..] => {
            let p = Path::new(src);
            mix::Mix::read(p)?.lane_edit(p, Path::new(dest), id, args)?;
        }
        ["mix-follow", src, dest, id, mode] => {
            let p = Path::new(src);
            mix::Mix::read(p)?.change_follow(p, Path::new(dest), id, mode)?;
        }
        ["mix-tempo", src, dest, t, bpm] => {
            let path = Path::new(src);
            let m = mix::Mix::read(path)?;
            let mut next = m.clone();
            next.grid.set(
                t.parse()?,
                if *bpm == "remove" {
                    None
                } else {
                    Some(bpm.parse()?)
                },
            )?;
            next.conform(path)?;
            m.save_copy(path, Path::new(dest), &next)?;
        }
        ["musicxml-import", score, dest] => {
            let mut m = mix::Mix::empty();
            m.import_midi(Path::new(score))?;
            m.publish_new(Path::new(dest))?;
        }
        ["midi-new", dest, id] => {
            let mut m = mix::Mix::empty();
            m.grid.snap = 2;
            m.midi_track(id)?;
            m.publish_new(Path::new(dest))?;
        }
        ["midi-import", src, dest, id]
        | ["midi-add", src, dest, id]
        | ["midi-edit", src, dest, id, ..] => {
            let path = Path::new(src);
            let m = mix::Mix::read(path)?;
            let mut copy = m.clone();
            if args[0] == "midi-import" {
                copy.import_midi(Path::new(id))?;
            } else if args[0] == "midi-add" {
                copy.midi_track(id)?;
            } else {
                copy.edit_midi(id, &args[4..])?;
            }
            m.save_copy(path, Path::new(dest), &copy)?;
        }
        ["midi-export", src, dest] => {
            mix::Mix::read(Path::new(src))?.write_midi(Path::new(dest))?
        }
        ["extension-enable" | "extension-remove", ..] => study::extension::manage(&args)?,
        ["mix-preview" | "mix-mcp" | "mix-apply" | "mix-revert", ..] => study::mixer::run(&args)?,
        ["score-scan", file, page, out] => {
            study::scan::scan(Path::new(file), page.parse()?, Path::new(out))?
        }
        ["score-import", draft, approved, out] => {
            study::scan::import(Path::new(draft), Path::new(approved), Path::new(out))?
        }
        ["mix-proof", src, out, reference, plugins @ ..] => proof::run(
            Path::new(src),
            Path::new(out),
            (*reference != "-").then(|| Path::new(reference)),
            plugins,
        )?,
        ["rpp-print", src, dir, plugins @ ..] => {
            rpp::print_mix(Path::new(src), Path::new(dir), plugins)?
        }
        ["rpp-export", src, out] => rpp::export(Path::new(src), Path::new(out))?,
        ["rpp-import", src, out] => rpp::import(Path::new(src), Path::new(out))?,
        ["share-plan", src, out] => share::plan(Path::new(src), Path::new(out))?,
        ["share-guide", src, out, plugins @ ..] => {
            share::guide(Path::new(src), Path::new(out), plugins)?
        }
        ["share-web", src, grant, out, plugins @ ..] => {
            share::package(Path::new(src), Path::new(grant), Path::new(out), plugins)?
        }
        ["share-check", path, sha] => share::verify(Path::new(path), sha)?,
        ["share", src, grant, out, plugins @ ..] => {
            share::prepare(Path::new(src), Path::new(grant), Path::new(out), plugins)?
        }
        ["video-track", src, out, movie, cuts, plugins @ ..] => media::track(
            Path::new(src),
            Path::new(out),
            Path::new(movie),
            Path::new(cuts),
            plugins,
        )?,
        ["video", src, out, layout, captions, plugins @ ..] => {
            media::video(Path::new(src), Path::new(out), layout, captions, plugins)?
        }
        ["to-disk", src, dest] => {
            let m = mix::Mix::read(Path::new(src))?;
            let mut copy = m.clone();
            copy.enable_disk();
            m.save_copy(Path::new(src), Path::new(dest), &copy)?;
        }
        [
            op @ ("practice" | "score-extension" | "score-preview" | "score-mcp" | "score-recipe"),
            src,
            id,
            first,
            last,
            out,
            rest @ ..,
        ] => {
            study::run(
                op,
                Path::new(src),
                id,
                first.parse()?,
                last.parse()?,
                Path::new(out),
                rest,
            )?;
        }
        [op @ ("score-apply" | "score-revert"), src, patch, dest] => study::apply(
            Path::new(src),
            Path::new(patch),
            Path::new(dest),
            *op == "score-revert",
        )?,
        ["session-disk", path, files @ ..] => {
            mix::Mix::disk_session(Path::new(path), files)?;
        }
        ["session", path, files @ ..] => {
            mix::Mix::from_files(Path::new(path), files)?;
        }
        ["mix-freeze", source, dest, id, plugins @ ..] => {
            let path = Path::new(source);
            mix::Mix::read(path)?.change_freeze(path, Path::new(dest), id, true, plugins)?
        }
        ["mix-thaw", source, dest, id] => {
            let path = Path::new(source);
            mix::Mix::read(path)?.change_freeze(path, Path::new(dest), id, false, &[])?
        }
        ["mix-relink", source, dirs @ ..] if dirs.len() <= 1 => {
            let path = Path::new(source);
            mix::Mix::read(path)?.relink(path, dirs.first().map(Path::new))?
        }
        ["mix-items", source, dest, args @ ..] => {
            let path = Path::new(source);
            mix::Mix::read(path)?.edit_items(path, Path::new(dest), args)?
        }
        ["mix-edit", source, dest, id, args @ ..] => {
            let path = Path::new(source);
            let m = mix::Mix::read(path)?;
            let mut copy = m.clone();
            copy.nodes
                .iter_mut()
                .find(|n| n.id == *id)
                .ok_or_else(|| anyhow::anyhow!("unknown node"))?
                .edit(path, args)?;
            m.save_copy(path, Path::new(dest), &copy)?;
        }
        ["mix-grid", source, dest, bpm, meter, snap] => {
            let path = Path::new(source);
            let base = mix::Mix::read(path)?;
            let mut next = base.clone();
            let (beats, unit) = meter
                .split_once('/')
                .ok_or_else(|| anyhow::anyhow!("expected time signature, e.g. 4/4"))?;
            next.grid = mix::grid::Grid {
                bpm: bpm.parse()?,
                beats: beats.parse()?,
                unit: unit.parse()?,
                snap: snap.parse()?,
                changes: base.grid.changes,
                meters: base.grid.meters,
            };
            next.conform(path)?;
            base.save_copy(path, Path::new(dest), &next)?;
        }
        ["mix-new", path, names @ ..] => mix::Mix::create(Path::new(path), names)?,
        ["mix", path, out, plugins @ ..] => {
            let path = Path::new(path);
            let m = mix::Mix::read(path)?;
            m.export(path, Path::new(out), plugins)?;
        }
        ["info", dir] => println!(
            "{}",
            serde_json::to_string_pretty(&Project::read(Path::new(dir))?)?
        ),
        ["render", dir, plugin, out, rev @ ..] if matches!(rev.len(), 0 | 1 | 2 | 4) => {
            let dir = Path::new(dir);
            let p = Project::read(dir)?;
            let block = rev
                .get(1)
                .map(|s| s.parse())
                .transpose()?
                .unwrap_or(host::BLOCK);
            let range = match rev {
                [_, _, start, end] => Some(start.parse()?..end.parse()?),
                _ => None,
            };
            let rev = rev
                .first()
                .map(|v| v.parse())
                .transpose()?
                .unwrap_or(p.head());
            p.render(dir, Path::new(plugin), rev, Path::new(out), block, range)?;
            println!("rendered revision {rev}");
        }
        ["review", a, b, start, end, out] => study::review(
            Path::new(a),
            Path::new(b),
            start.parse()?,
            end.parse()?,
            Path::new(out),
        )?,
        ["decide", dir, choice, reason] => study::decide(Path::new(dir), choice, reason)?,
        ["compare", a, b, r @ ..] => {
            let allowed = match r {
                [] => 0..0,
                [start, end] => start.parse()?..end.parse()?,
                _ => bail!("{HELP}"),
            };
            let diff = project::compare(Path::new(a), Path::new(b), allowed)?;
            println!("{}", serde_json::to_string(&diff)?);
            ensure!(diff.passed, "audio differs outside the allowed range");
        }
        [
            op @ ("restore" | "gain" | "replace" | "param"),
            dir,
            parent,
            values @ ..,
        ] => {
            let dir = Path::new(dir);
            let lock = File::open(dir)?;
            lock.try_lock()?;
            let mut p = Project::read(dir)?;
            ensure!(
                p.head() == parent.parse::<usize>()?,
                "stale revision (current: {})",
                p.head()
            );
            match (*op, values) {
                ("gain", [plugin, db]) => {
                    let scaled = db.parse::<f64>()? * 1000.;
                    ensure!(
                        (-60000.0..=12000.0).contains(&scaled)
                            && (scaled - scaled.round()).abs() < 1e-7,
                        "gain must be -60..12 dB in 0.001 dB steps"
                    );
                    p.set_gain(dir, Path::new(plugin), scaled.round() as i32)?;
                }
                ("param", [plugin, key, v]) => p.set_blade(dir, Path::new(plugin), key, v)?,
                ("restore", [rev]) => p.restore(dir, rev.parse()?)?,
                ("replace", [plugin, id, file, extra @ ..]) if extra.len() <= 1 => p.replace(
                    dir,
                    Path::new(plugin),
                    id.parse()?,
                    Path::new(file),
                    extra.first().map(|s| s.parse()).transpose()?.unwrap_or(0),
                )?,
                _ => bail!("{HELP}"),
            }
            println!("revision {}", p.head());
        }
        _ => bail!("{HELP}"),
    }
    Ok(())
}
