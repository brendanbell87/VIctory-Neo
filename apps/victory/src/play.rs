//! `victory play`, and `victory` started with no command at all (a double
//! click): the title with the settings this fork plays with, so that the
//! program alone, put beside the title's `game_scarlett_master.exe`, is all
//! there is to start. What `scripts\play-foxhound.ps1` does, built in.
//!
//! Nothing is written beside the program or into the title's folder: the
//! settings the F1 menu saves (`victory-settings.txt`), the logs and NVIDIA's
//! files are kept under `%LOCALAPPDATA%\victory`, where the caches and the
//! saves already are.
//!
//! NVIDIA's DLSS and frame generation files are NVIDIA's and are not part of
//! this program. Where they are missing, the first start asks once whether to
//! fetch them from NVIDIA's own GitHub (`victory get-dlss` does it later);
//! without them the title runs with its own upscaling.
//!
//! AMD's FSR 3 frame generation files are AMD's, likewise: on a card without
//! DLSS Frame Generation (or with FSR 3 chosen in F1) the first start asks
//! once whether to fetch them from AMD's own GitHub (`victory get-fsr`).
//! With `--fsr <mode>` AMD's own upscaler takes DLSS's place (a third file
//! of AMD's), and FSR 3 frame generation then runs without DLSS: for cards
//! that have none.
//!
//! The one thing that goes beside the program: on a PC whose Direct3D 12 runs
//! no shader model 6.6 (Windows 10's own stops at 6.5), Microsoft's newer
//! runtime, `D3D12\D3D12Core.dll` from Microsoft's NuGet package, after asking
//! (`victory get-d3d12`). Windows loads it only from there (main.rs).
//!
//! MFG Unlocker, someone else's mod that unlocks DLSS Frame Generation on RTX
//! 20 and 30 cards, is an option (F1, MFG UNLOCKER; off by default, asked once
//! on such a card): on, it is fetched from its author's GitHub release into
//! `%LOCALAPPDATA%\victory\mfg-unlocker` and loaded by this program at the
//! start (`victory get-mfg` fetches it by hand). It writes its own logs and
//! settings beside the program.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The title's executable, looked for beside this program.
const GAME: &str = "game_scarlett_master.exe";

/// `scripts\get-nvidia-sdks.ps1`, run by Windows PowerShell.
const FETCH: &str = include_str!("../../../scripts/get-nvidia-sdks.ps1");

/// `scripts\get-amd-fsr.ps1`, run by Windows PowerShell.
const FETCH_FSR: &str = include_str!("../../../scripts/get-amd-fsr.ps1");

/// `scripts\get-d3d12.ps1`, run by Windows PowerShell.
const FETCH_D3D12: &str = include_str!("../../../scripts/get-d3d12.ps1");

/// The two AMD files FSR 3 frame generation loads.
const FSR_FILES: [&str; 2] = ["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_framegeneration_dx12.dll"];
/// AMD's upscaler for PCs, which `--fsr` (and `--fg-type fsr4`) puts in DLSS's place.
const FSR_UPSCALER: &str = "amd_fidelityfx_upscaler_dx12.dll";
/// `--fsr`: off, or the scene's share of the picture, as DLSS's modes name it (native: all of it).
const FSR_MODES: [&str; 7] = ["auto", "off", "native", "quality", "balanced", "performance", "ultraperformance"];

/// The settings the title is started with (`scripts\play-foxhound.ps1` has
/// the same, with what each is for).
const SETTINGS: &[(&str, &str)] = &[
    // Submission and copy machinery
    ("VICTORY_THIN", "1"),
    ("VICTORY_JOIN_PARTS", "8"),
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_STEPS", "2"),
    // Not VICTORY_CARD_AWAKE (a compute job kept running between the submissions): measured in
    // the game it was slower, 17.4 frames a second against 19.0 on an RTX 4070 Ti SUPER, and it
    // held a menu back (#771). `--set VICTORY_CARD_AWAKE=1` turns it on.
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
    ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_SHOW_AFTER", "1"),
    ("VICTORY_MAP_THREADS", "1"),
    // A frame's texture passes within 8 ms together; helpers woken at each submission's start
    // (foxhound 0.2.0-pre.4, from its PR #13; its launcher sets 8 and 1)
    ("VICTORY_TEXSPK_PASS_MS", "8"),
    ("VICTORY_PASSES_HOT", "1"),
    // The layer's threads a frame waits for, above normal priority (foxhound: cutscene worst second 74.8 -> 63.8 ms)
    ("VICTORY_HELPER_PRIORITY", "1"),
    // Shader writes into big write-combined copies stay on the card
    ("VICTORY_WC_NO_BACK", "1"),
    ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
    // The title's page-mapping copies kept without Windows views
    ("VICTORY_SOFT_VIEWS", "copies"),
    // Textures
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_RIPE_BLOCKS", "0"),
    ("VICTORY_TEXTURE_NO_WAIT", "1"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"),
    ("VICTORY_POOL_SMALL", "0"),
    ("VICTORY_TABLED_REREAD", "1"),
    ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    // Descriptor heaps' records
    ("VICTORY_HEAP_SYNC_FIRST", "1"),
    ("VICTORY_SYNC_IN_PLACE", "1"),
    ("VICTORY_SPANS_QUICK", "1"),
    ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
    // Light without the title's ray tracing
    ("VICTORY_AMBIENT", "0.8"),
    ("VICTORY_AMBIENT_AIR", "1.5"),
    ("VICTORY_AMBIENT_SPECULAR", "1"),
    // Indoors, without it: the reflections the title resolves hold the sky's light (a
    // terrarium's glass, a table top and a floor show white), and the dust in the air is lit
    // as under the open sky (white specks)
    ("VICTORY_AMBIENT_REFLECT", "1"),
    ("VICTORY_AMBIENT_REFLECT_IN", "CS_TemporalResolve2_Opaque,CS_TemporalResolve1_Alpha"),
    ("VICTORY_AMBIENT_ALPHA", "4"),
    // Rays miss every node while the structure builder is off (no garbage
    // light from unbuilt structures: purple/magenta plants)
    ("VICTORY_BVH_MISS", "1"),
    // NaN and infinity in written colours become 0 (no black blobs spread
    // by blur and the temporal upscaler)
    ("VICTORY_NAN_SCRUB", "1"),
    // Pixel programs keep the console's early depth test
    ("VICTORY_EARLY_DEPTH", "1"),
    // 默认跳过人脸重定位和热浪过程；启用人脸修复的启动器会只保留热浪跳过。
    // Left out: the face-relocation compute and the heat-haze pass
    ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
    // Pipelines the title makes are written down, for `victory warm`
    ("VICTORY_PIPELINE_BOOK", "1"),
    // (The tree this is built on turns the memory stack on here: VICTORY_SLOT_EVICT,
    // VICTORY_ALLOCATOR_TRIM, VICTORY_BUDGET_PACK. Not in Neo: in the prologue's cell on an
    // RTX 3090 Ti it took 38.5 frames a second where 39.4 ran without, and the process held as
    // much memory either way; `--set VICTORY_SLOT_EVICT=1` and so on turn it on.)
    // Neo, measured in the prologue's cell on an RTX 3090 Ti and a Ryzen 9 9950X3D (README):
    // the title's write faults open their block without the write watch's one lock, and a
    // store that faults is done beside the guard (one that changes nothing is left out)
    ("VICTORY_FAULT_UNLOCKED", "1"),
    ("VICTORY_STORE_BESIDE", "1"),
    // Big copies in the card's memory compared only where written lately (upstream pull request
    // 501; docs/speed-methods.md: 40.1 and 40.0 frames a second against 39.4 and 39.0 on a Ryzen 9
    // 9950X3D, the picture the same cell by cell). On a Ryzen 9 5900X with an RTX 3080 those
    // compares were 13.6 to 17.6 ms of the submitting thread's 70 to 86 ms a frame (a cutscene at
    // night, 2026-12-01). `--set VICTORY_LAZY_COMPARE_MB=0` turns it off.
    ("VICTORY_LAZY_COMPARE_MB", "64"),
    ("VICTORY_LAZY_NARROW", "1"),
    // On a processor of two dies the layer's own threads keep to the die the title does not use
    ("VICTORY_OWN_CPUS", "auto"),
    // Neo keeps that placement and leaves upstream's own off (its pull request 1093: the whole
    // process on the cache die, the submitting thread on a core of its own). Together they
    // stalled: in the prologue's cell at 2560x1440 on a Ryzen 9 9950X3D, Neo's alone ran 34.9 and
    // 34.7 frames a second, both 31.9 with frames of up to 2.2 s, upstream's alone 8.1.
    ("VICTORY_CACHE_CORES", "0"),
    ("VICTORY_SUBMIT_CORE", "0"),
    // The title's own rate is 60, not 30: above 30 frames a second it would otherwise step
    // 1/30 s a frame and run fast (the same loop of an idle animation 6.07 s at 36.8 frames a
    // second without, 7.43 s with; 7.33 s at 30)
    ("VICTORY_FRAME_INTERVAL_MS", "16.667"),
];

/// Path settings a start keeps from its surroundings; every other
/// `VICTORY_...` variable is cleared before the settings are put in (a
/// restart from the menu inherits the last run's).
///
/// `VICTORY_HOME` and `VICTORY_ADAPTER` are read again after the clearing:
/// the cache and save folders (`Config::load` in `run`), the restart the F1
/// menu or the warm-up starts (which inherits this environment), and the
/// card the host device is made on. Cleared, the caches and saves went to
/// `%LOCALAPPDATA%` with `VICTORY_HOME` set (#472), and a named card was
/// passed over for the one with the most memory.
const KEPT: &[&str] = &[
    "VICTORY_HOME",
    "VICTORY_ADAPTER",
    "VICTORY_CONFIG",
    "VICTORY_GAME_DIR",
    "VICTORY_CACHE_DIR",
    "VICTORY_DATA_DIR",
    "VICTORY_STREAMLINE_DIR",
    "VICTORY_FIDELITYFX_DIR",
    "VICTORY_LOG",
    "VICTORY_NATIVE_MOUSE",
    "VICTORY_MOUSE_SENS",
    "VICTORY_MOUSE_INVERT_Y",
    "VICTORY_WHEEL_SENS",
    "VICTORY_WHEEL_SCROLL_INVERT",
    "VICTORY_VEHICLE_AUTO_CENTER",
    "VICTORY_PROMPTS",
];

const FG_TYPES: [&str; 4] = ["auto", "dlss", "fsr", "fsr4"];
/// The default mouse and keyboard bindings, written beside the settings on first use.
const MNK_BINDINGS: &str = include_str!("../../../bindings.ini");

const RESOLUTIONS: [&str; 3] = ["1440", "1080to1440", "4k"];
const DLSS_MODES: [&str; 6] = ["off", "dlaa", "quality", "balanced", "performance", "ultraperformance"];
/// The Series S scene heights the F1 menu offers and the DLSS mode of each: the picture
/// is 1920x1080, the scene that mode's share of it (720: the game's own size, and what
/// it stays at without DLSS: the title's own FidelityFX path from 540 stopped it at the
/// start, 0xc0000094, a division by zero in the title, 2026-11-28).
/// 360 (ultra performance) is also the one size DLSS takes where a driver-side DLSS override
/// at ultra performance answers 640x360 for every mode (an RTX 3060, 2026-11-28).
const S_SIZES: [(&str, &str); 5] =
    [("1080", "dlaa"), ("720", "quality"), ("626", "balanced"), ("540", "performance"), ("360", "ultraperformance")];

#[derive(clap::Args, Clone, Debug)]
pub(crate) struct Play {
    /// The title's executable. Without it: `game_scarlett_master.exe` beside
    /// this program, else in the current folder.
    exe: Option<PathBuf>,
    /// The Series S profile (1280x720 inside: faster, softer).
    #[arg(long)]
    series_s: bool,
    /// With `--series-s`: a 2560x1440 picture in place of the console's
    /// 1920x1080 (for a 1440p monitor). The scene is the DLSS mode's share of
    /// it: performance is 1280x720, the console's own scene; without DLSS it
    /// is 1707x960.
    #[arg(long = "s-1440")]
    s_1440: bool,
    /// The Series X profile's picture. 1440: 2560x1440 (the scene is the upscaler's
    /// mode's share of it, see `--dlss`); 1080to1440: the same picture from a
    /// 1920x1080 scene upscaled by the title (only with no upscaler: `--dlss off`,
    /// no `--fsr`); 4k: the stock 3840x2160 output.
    #[arg(long, default_value = "1440", value_parser = RESOLUTIONS)]
    res: String,
    /// NVIDIA DLSS in place of the title's upscaling (RTX cards; `victory get-dlss`
    /// fetches NVIDIA's files). The mode is the scene's share of the picture's width
    /// and height: dlaa all of it, quality 67 %, balanced 58 %, performance 50 %,
    /// ultraperformance 33 % (smaller: faster, softer). off: the title's own upscaling.
    /// With `--series-s`, dlaa (and `--fsr native`) stops the title at its start, so
    /// quality is used there.
    #[arg(long, default_value = "quality", value_parser = DLSS_MODES)]
    dlss: String,
    /// Frame generation on from the start: frames shown for each one rendered, 2 to 6
    /// (AMD FSR 3: 2 at most). Which one: `--fg-type`. It needs an upscaler, `--dlss`
    /// or `--fsr`. Without it, it is off (see `--framegen-ready`).
    #[arg(long, value_parser = clap::value_parser!(u32).range(2..=6))]
    framegen: Option<u32>,
    /// Frame generation made ready but off at the start, so that the F1 menu
    /// switches it while playing. Not by default: ready but off, frames go
    /// through Streamline's swap chain, which held an RTX 5070 Ti's first
    /// playable part at 14 a second (20 without).
    #[arg(long)]
    framegen_ready: bool,
    /// (The default now; still taken.)
    #[arg(long)]
    no_framegen_ready: bool,
    /// Which frame generation `--framegen` turns on. auto: NVIDIA's DLSS frame
    /// generation where the card has it (RTX 40 and later), else AMD FSR 3; dlss:
    /// NVIDIA's only (needs `--dlss`); fsr: AMD FSR 3 on any card, 2X at most, on
    /// DLSS's upscaling or on `--fsr`'s; fsr4: experimental AMD FSR 4 on AMD's own
    /// upscaler (2X at most; Radeon RX 9000 class). AMD's files: `victory get-fsr`
    /// (`VICTORY_FIDELITYFX_DIR`, else a `fidelityfx` folder beside this program).
    #[arg(long, default_value = "auto", value_parser = FG_TYPES)]
    fg_type: String,
    /// AMD's own upscaler (FSR, from AMD's FidelityFX files) in place of
    /// DLSS and of the title's upscaling, with the scene at this mode's share of the
    /// picture (`VICTORY_PC_FSR=1`): native all of it, then as `--dlss`'s modes, quality
    /// 67 %, balanced 58 %, performance 50 %, ultraperformance 33 %. It runs on any card,
    /// and AMD FSR 3 frame generation (`--framegen 2`) then needs no DLSS. auto: quality
    /// on a card without DLSS (a Radeon, an Arc, a GTX) once AMD's files are here, off on
    /// an RTX card. off: not used. A mode named here leaves `--dlss` out, on an RTX card
    /// too. `victory get-fsr` fetches AMD's files.
    #[arg(long, default_value = "auto", value_parser = FSR_MODES)]
    fsr: String,
    /// Frames a second at most (30: the title's own rate; 1000: no cap).
    #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u32).range(1..=1000))]
    fps: u32,
    /// Keyboard and mouse: the mouse aims the camera directly, with no stick in
    /// between (native mouse aiming, `VICTORY_NATIVE_MOUSE=1`; title build
    /// 1.0.2.1). `[` and `]` change its sensitivity, F5 lets the mouse go.
    #[arg(long)]
    native_mouse: bool,
    /// Keyboard and mouse: a key layout in place of a controller
    /// (`VICTORY_PAD_KEYS`). `pc`: W A S D, Left Shift, Space, F, R, Tab, Q/E;
    /// single keys may follow it (`pc,G=Y`). The game's prompts then show
    /// these keys.
    #[arg(long, value_name = "LAYOUT")]
    keys: Option<String>,
    /// Even frames: the frame rate follows what the scene holds (`VICTORY_PACE=1`). A
    /// whole rate the frames can keep is held (one lower when they come late, one higher
    /// when they have kept it for a while), so frames wait for their turn instead of
    /// coming as they are made. A little slower than uncapped, and steadier; `--fps`
    /// still caps it. Title build 1.0.2.1.
    #[arg(long)]
    smooth: bool,
    /// (The default now; still taken.)
    #[arg(long, conflicts_with = "keep_memory")]
    low_memory: bool,
    /// Leave the game's memory with it (`VICTORY_LOW_MEMORY=0`). Without this, the part of
    /// the game's memory it does not touch is handed back to Windows when the PC runs
    /// short and whenever the game holds more than two fifths of the PC's memory (20 GB at
    /// most): 6 to 16 GB in memory where it was 40. It waits while the display driver
    /// makes pipelines.
    #[arg(long)]
    keep_memory: bool,
    /// For a card with little memory: no texture is kept larger than this many texels a
    /// side on the card (`VICTORY_TEXTURE_MAX`; 2048 or 1024). More textures fit in the
    /// card's memory; they are softer up close. 0: not given, which is no cap, except
    /// on a card under 9 GB, which starts with 1024 (`--set VICTORY_TEXTURE_MAX=0`: none).
    #[arg(long, default_value_t = 0, value_name = "TEXELS", value_parser = clap::value_parser!(u32).range(0..=8192))]
    texture_max: u32,
    /// The graphics card's own memory in MB, for the settings a card with little of it
    /// starts with (under 9,000: an 8 GB card). Found out unless given; 0: not looked for.
    #[arg(long, value_name = "MB")]
    card_mb: Option<u64>,
    /// Add or override a switch, as often as needed: `--set VICTORY_X=1`.
    #[arg(long = "set", value_name = "NAME=VALUE")]
    more: Vec<String>,
    /// Make every shader before the title starts (`victory preload`, as the
    /// F1 menu's "PRELOAD SHADERS" does): a while, maybe long.
    #[arg(long)]
    pub(crate) preload: bool,
}

/// What a preload is, said before it begins.
pub(crate) fn explain_preload() {
    println!();
    println!("Preloading shaders: every shader of the title is translated, then the pipelines the game");
    println!("made in earlier runs are built, and those it needs while loading are stored where it loads");
    println!("them from at the start, so it does not stop to make them while you play.");
    println!("This takes a while, and possibly a long time, depending on your hardware (CPU above all).");
    println!("What is done is kept: stopped (close this window), the next preload goes on from there.");
    println!("A later update of this build, or a new graphics driver, may need a new preload.");
    println!();
}

/// Runs `victory preload` over the title's folder with this start's settings
/// (the translations depend on them), then lets the start go on, whatever came of it.
pub(crate) fn preload(exe: &Path) {
    let folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let began = std::time::Instant::now();
    let done = std::env::current_exe().and_then(|program| {
        std::process::Command::new(program)
            .arg("preload")
            .arg(&folder)
            // Its own lines in this window; the start's log is the title's.
            .env_remove("VICTORY_LOG_FILE")
            .status()
    });
    let minutes = began.elapsed().as_secs_f64() / 60.0;
    match done {
        Ok(s) if s.success() => println!("Shaders preloaded in {minutes:.1} min. Starting the game."),
        Ok(s) => println!("The preload stopped ({s}) after {minutes:.1} min; what it did is kept. Starting the game."),
        Err(e) => println!("The preload did not start ({e}). Starting the game."),
    }
}

/// `path` without the verbatim prefix `fs::canonicalize` gives it on Windows:
/// `\\?\C:\x` becomes `C:\x`, and a network share's `\\?\UNC\server\share\x`
/// (or a mapped drive's) becomes `\\server\share\x`.
fn without_verbatim_prefix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => PathBuf::from(format!(r"\\{rest}")),
        None => PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(text)),
    }
}

/// `%LOCALAPPDATA%\victory`, or the folder `VICTORY_HOME` names.
fn home() -> Result<PathBuf> {
    if let Some(home) = victory_core::config::home_override() {
        return Ok(home);
    }
    let base = std::env::var_os("LOCALAPPDATA").context("no %LOCALAPPDATA% to keep settings and logs in")?;
    Ok(PathBuf::from(base).join("victory"))
}

/// Where `victory get-dlss` puts NVIDIA's files.
fn nvidia_home() -> Result<PathBuf> {
    Ok(home()?.join("nvidia-sdk"))
}

fn has_streamline(dir: &Path) -> bool {
    dir.join("sl.interposer.dll").is_file()
}

/// The folder with NVIDIA's files: the one `VICTORY_STREAMLINE_DIR` names,
/// where `get-dlss` puts them, or beside this program (a repository's
/// `nvidia-sdk`, or the files themselves).
fn streamline_dir(here: &Path) -> Option<PathBuf> {
    let named = std::env::var_os("VICTORY_STREAMLINE_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    let ours = nvidia_home().ok().map(|d| d.join("Streamline").join("bin").join("x64"));
    let beside = [here.join("nvidia-sdk").join("Streamline").join("bin").join("x64"), here.to_path_buf()];
    named.into_iter().chain(ours).chain(beside).find(|d| has_streamline(d))
}

/// Where `victory get-fsr` puts AMD's files.
fn amd_home() -> Result<PathBuf> {
    Ok(home()?.join("amd-fidelityfx"))
}

fn has_fsr(dir: &Path) -> bool {
    FSR_FILES.iter().all(|f| dir.join(f).is_file())
}

/// The folder has AMD's upscaler too (`--fsr`).
fn has_upscaler(dir: &Path) -> bool {
    dir.join(FSR_UPSCALER).is_file()
}

/// The folder with AMD's FSR 3 files: the one `VICTORY_FIDELITYFX_DIR` names,
/// where `get-fsr` puts them, or beside this program (a `fidelityfx` folder,
/// a repository's `amd-sdk`, or the files themselves).
/// `upscaler`: one that has AMD's upscaler as well.
fn fidelityfx_dir(here: &Path, upscaler: bool) -> Option<PathBuf> {
    let named = std::env::var_os("VICTORY_FIDELITYFX_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    let ours = amd_home().ok();
    let beside = [here.join("fidelityfx"), here.join("amd-sdk").join("FidelityFX").join("bin"), here.to_path_buf()];
    named.into_iter().chain(ours).chain(beside).find(|d| has_fsr(d) && (!upscaler || has_upscaler(d)))
}

/// The lines `NAME=value` of the menu's file.
fn parse_menu(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(k, _)| {
            k.starts_with("VICTORY_") && k.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect()
}

/// A graphics card with less memory of its own than this many MB starts with the settings of
/// [`small_card`]: 8 GB cards report 7,900 to 8,200.
const SMALL_CARD_MB: u64 = 9_000;

/// The card's own memory in MB: `--card-mb`, else asked of the card the layer will use
/// (`None`: not looked for, or no card found).
fn card_mb(o: &Play) -> Option<u64> {
    match o.card_mb {
        Some(0) => None,
        Some(mb) => Some(mb),
        #[cfg(windows)]
        None => victory_shader::emit::host::hardware_adapter().map(|(_, _, own)| own >> 20),
        #[cfg(not(windows))]
        None => None,
    }
}

/// What a card with little memory of its own starts with (the saved menu and `--set` still
/// win). With the defaults such a card went over its budget at the first scene change and
/// stayed there at 2 to 3 frames a second, textures waiting as blurred or black squares
/// (KyleS98/VIctory-Neo issues 10 and 23: an RX 6600 and an RTX 5060, 8 GB). What changed that
/// on the RX 6600, measured by its owner: textures as allocations of their own (blocks of
/// 64 MiB kept 1.5 to 1.7 GB free inside them that nothing else could use), idle textures let
/// go although a slot still shows them, the lists' allocators renewed, and less of the card
/// kept back for render targets, which was sized for a 1440p picture (3,072 MB; 590 to 705 MB
/// were used at 720p). Without frame generation the textures also get more of the budget (94 %
/// against 90); with it the fifth it needs stays free.
///
/// And no texture larger than 1024 texels a side on the card (`VICTORY_TEXTURE_MAX`, from
/// caiocpl/victory-low-end; `--texture-max 2048`, or `--set VICTORY_TEXTURE_MAX=0` for none):
/// on that RX 6600 in the open world, its owner's runs over one route (issue 10, 30 November),
/// the median went from 14.6 to 17.3 frames a second, the game no longer stood still for 3 to
/// 10 s while driving fast, and fewer surfaces stayed white; nothing looked softer to them.
/// In the prologue's cell on a stand-in it changed nothing (38.5 against 38.7).
fn small_card(series_s: bool, framegen: bool) -> Vec<(&'static str, &'static str)> {
    let mut s = vec![
        ("VICTORY_TEXTURE_MAX", "1024"),
        ("VICTORY_TEXTURE_POOL", "0"),
        ("VICTORY_SLOT_EVICT", "1"),
        ("VICTORY_ALLOCATOR_TRIM", "1"),
        ("VICTORY_CARD_ROOM_FOR_TARGETS_MB", if series_s { "256" } else { "768" }),
    ];
    if !framegen {
        s.push(("VICTORY_TEXTURE_ROOM_PERCENT", "94"));
    }
    s
}

/// The console profile, the DLSS mode and the Series S scene's height asked for, by the
/// options and by what the F1 menu saved, and whether the Series S profile was asked for a
/// scene as large as its picture (DLSS's dlaa, `--fsr native`, the menu's 1920x1080 row).
/// That stops the title at its start (0x80000003 at +0x2219650: five of five starts on
/// 2026-11-30, with DLSS and with AMD's upscaler, and on the build before `--fsr` too), so
/// quality, the game's own 1280x720, is what is answered in its place.
fn scene<'a>(o: &'a Play, menu: &'a [(String, String)]) -> (bool, &'a str, &'a str, bool) {
    let saved = |k: &str| menu.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let series_s = saved("VICTORY_MENU_CONSOLE").map_or(o.series_s, |c| c == "series-s");
    let mut dlss = saved("VICTORY_MENU_DLSS").filter(|d| DLSS_MODES.contains(d)).unwrap_or(&o.dlss);
    // Series S picture: the scene's size, which with DLSS on is its mode (the menu keeps the
    // two matched); not saved yet, it is the DLSS mode's.
    let mut s_res = saved("VICTORY_MENU_S_RES")
        .and_then(|r| S_SIZES.iter().find(|(h, _)| *h == r))
        .or_else(|| S_SIZES.iter().find(|(_, m)| *m == dlss))
        .map_or("720", |(h, _)| *h);
    if series_s
        && dlss != "off"
        && let Some((_, mode)) = S_SIZES.iter().find(|(h, _)| *h == s_res)
    {
        dlss = *mode;
    }
    // (`--set VICTORY_S_FULL_SCENE=1`: left as asked, for a PC where it does run.)
    let replace = series_s && !o.more.iter().any(|m| m.replace(' ', "") == "VICTORY_S_FULL_SCENE=1");
    let full = replace && if fsr_off(&o.fsr) { dlss == "dlaa" } else { o.fsr == "native" };
    if replace && dlss == "dlaa" {
        (dlss, s_res) = ("quality", "720");
    }
    (series_s, dlss, s_res, full)
}

/// The settings of a start and whether it is the Series S profile: the
/// options, what the menu saved over them (`menu`), `--set` over both.
/// `streamline`: the folder with NVIDIA's files, if there is one.
/// (`--fsr auto` is off here: [`prepare`] has said what it is on this PC before.)
fn settings(o: &Play, menu: &[(String, String)], streamline: Option<&Path>) -> (BTreeMap<String, String>, bool) {
    let saved = |k: &str| menu.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let (series_s, dlss, s_res, s_full) = scene(o, menu);
    let res = saved("VICTORY_MENU_RES").filter(|r| RESOLUTIONS.contains(r)).unwrap_or(&o.res);
    // 0: off; 2 to 6: that many frames shown for each one rendered (1, from an older file: 2).
    let (mut framegen, mut times) = (o.framegen.is_some(), o.framegen.unwrap_or(2));
    if let Some(saved) = saved("VICTORY_MENU_FRAMEGEN") {
        let n = saved.parse::<u32>().ok().filter(|n| (1..=6).contains(n));
        framegen = n.is_some();
        if let Some(n) = n.filter(|n| *n >= 2) {
            times = n;
        }
    }
    let fg_type = saved("VICTORY_MENU_FG_TYPE").filter(|t| FG_TYPES.contains(t)).unwrap_or(&o.fg_type);
    // AMD's own upscaler in DLSS's place: asked for (`--fsr`), or with FSR 4 (upstream).
    let fsr4 = fg_type == "fsr4";
    // (`native` on the Series S profile: quality, see `scene`.)
    let fsr_mode = Some(o.fsr.as_str()).filter(|m| !fsr_off(m)).map(|m| match m {
        "native" if s_full => "quality",
        "native" => "dlaa",
        m => m,
    });
    let pc_fsr = fsr4 || fsr_mode.is_some();
    let fps = saved("VICTORY_MENU_FPS")
        .and_then(|f| f.parse::<u32>().ok())
        .filter(|f| (1..=1000).contains(f))
        .unwrap_or(o.fps);

    let mut s: BTreeMap<String, String> = SETTINGS.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    if !series_s {
        match res {
            "1440" => set("VICTORY_NATIVE_1440P", "1"),
            "1080to1440" => set("VICTORY_RENDER_1080P", "1"),
            _ => {}
        }
    } else if o.s_1440 {
        // The Series S preset with a 2560x1440 picture (`native_1440p::prepare`).
        set("VICTORY_NATIVE_1440P", "1");
    }
    let (mut dlss_on, mut framegen_x) = (false, None);
    if pc_fsr {
        set("VICTORY_PC_FSR", "1");
        set("VICTORY_DLSS_MODE", fsr_mode.unwrap_or("quality"));
    }
    if !pc_fsr && dlss != "off"
        && let Some(dir) = streamline
    {
        dlss_on = true;
        set("VICTORY_DLSS", "1");
        set("VICTORY_DLSS_MODE", dlss);
        set("VICTORY_STREAMLINE_DIR", &dir.to_string_lossy());
        if framegen {
            framegen_x = Some(times);
        } else if o.framegen_ready && !o.no_framegen_ready {
            framegen_x = Some(0); // ready, off
        }
        if let Some(x) = framegen_x {
            set("VICTORY_FRAMEGEN", "1");
            set("VICTORY_FRAMEGEN_X", &x.to_string());
            // Frame generation takes 1.5 to 2 GB of the card's memory, which the layer
            // otherwise fills with textures: on from the start it is left a fifth of the
            // budget; ready but off, a little less is held back.
            set("VICTORY_TEXTURE_ROOM_PERCENT", if framegen { "80" } else { "86" });
        }
    }
    // AMD FSR 3 frame generation, made ready as DLSS frame generation is: auto, the layer uses
    // it only where DLSS frame generation does not run; fsr, DLSS frame generation is not asked.
    // The layer checks the files and the card and says at the start what runs and why not.
    // FSR 3 needs DLSS's upscaling here. With the title's FidelityFX left
    // with AMD's files, the title stopped during the boot screens
    // (0x80000003 at +0x2219650, or exit code 3; #331, #459: --no-framegen-ready avoided it).
    let wants_fg = framegen || o.framegen_ready && !o.no_framegen_ready;
    if (pc_fsr || dlss_on) && fg_type != "dlss" && wants_fg {
        set("VICTORY_FSR_FRAMEGEN", if fsr4 { "4" } else { "1" });
        if matches!(fg_type, "fsr" | "fsr4") {
            s.remove("VICTORY_FRAMEGEN");
        }
        let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
        let x = *framegen_x.get_or_insert(if framegen { times } else { 0 });
        set("VICTORY_FRAMEGEN_X", &x.to_string());
        if !s.contains_key("VICTORY_TEXTURE_ROOM_PERCENT") {
            s.insert("VICTORY_TEXTURE_ROOM_PERCENT".to_owned(), if framegen { "80" } else { "86" }.to_owned());
        }
    }
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    set("VICTORY_FRAME_INTERVAL_US", &(1_000_000.0 / f64::from(fps)).round().to_string());
    // The title's own rate with it (`VICTORY_FRAME_INTERVAL_MS`, 60 in `SETTINGS`): a cap under 60
    // is the rate the title is given too, 30 its own.
    if (1..60).contains(&fps) {
        set("VICTORY_FRAME_INTERVAL_MS", &format!("{:.3}", 1000.0 / f64::from(fps)));
    }
    if card_mb(o).is_some_and(|mb| mb < SMALL_CARD_MB) {
        for (k, v) in small_card(series_s, framegen_x.is_some()) {
            s.insert(k.to_owned(), v.to_owned());
        }
    }
    for (k, v) in menu.iter().filter(|(k, _)| !k.starts_with("VICTORY_MENU_")) {
        if v.is_empty() {
            s.remove(k);
        } else {
            s.insert(k.clone(), v.clone());
        }
    }
    // Keyboard and mouse, as options of their own (launchers read `play --help`); a `--set`
    // of the same switch still wins.
    if o.native_mouse {
        s.insert("VICTORY_NATIVE_MOUSE".to_owned(), "1".to_owned());
    }
    if let Some(keys) = o.keys.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        s.insert("VICTORY_PAD_KEYS".to_owned(), keys.to_owned());
    }
    if o.smooth {
        s.insert("VICTORY_PACE".to_owned(), "1".to_owned());
    }
    if o.texture_max > 0 {
        s.insert("VICTORY_TEXTURE_MAX".to_owned(), o.texture_max.to_string());
    }
    // (Neither: handed back, the layer's default.)
    if o.low_memory {
        s.insert("VICTORY_LOW_MEMORY".to_owned(), "1".to_owned());
    } else if o.keep_memory {
        s.insert("VICTORY_LOW_MEMORY".to_owned(), "0".to_owned());
    }
    for (k, v) in o.more.iter().filter_map(|m| m.split_once('=')) {
        s.insert(k.trim().to_owned(), v.trim().to_owned());
    }
    // For the menu: what it shows as the current choices.
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    set("VICTORY_MENU_CONSOLE", if series_s { "series-s" } else { "series-x" });
    set("VICTORY_MENU_RES", res);
    set("VICTORY_MENU_S_RES", if dlss_on { s_res } else { "720" });
    // The Series S picture's size, for the menu's labels of the scene sizes.
    set("VICTORY_MENU_S_OUT", if o.s_1440 { "1440" } else { "1080" });
    set("VICTORY_MENU_DLSS", if dlss_on { dlss } else { "off" });
    let menu_framegen = if pc_fsr && framegen { times } else { framegen_x.unwrap_or(0) };
    set("VICTORY_MENU_FRAMEGEN", &menu_framegen.to_string());
    set("VICTORY_MENU_FG_TYPE", fg_type);
    set("VICTORY_MENU_FPS", &fps.to_string());
    (s, series_s)
}

/// `year-month-day-hour-minute-second` (UTC) of `seconds` since 1970.
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // (Howard Hinnant's civil-from-days.)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// A new log file's name under `logs`, the ten newest of ours kept. The
/// process id is part of it: two starts in one second (a test beside a
/// player's own start, 2026-11-26) had the same name, and one of them was
/// left without a log.
fn log_file(logs: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(logs).with_context(|| format!("creating {}", logs.display()))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // ("play-": the name before 2026-11-27; it sorts first, so goes first.)
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(LOG_PREFIX) || n.to_string_lossy().starts_with("play-")))
        .collect();
    old.sort();
    for gone in old.iter().rev().skip(9) {
        let _ = std::fs::remove_file(gone);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Ok(logs.join(format!("{LOG_PREFIX}{}-{}.log", stamp(now), std::process::id())))
}

/// The start of the built-in launcher's log names (scripts\play-foxhound.ps1's
/// are `victory-nvidia-<date>-<time>.log`, kept apart from these).
const LOG_PREFIX: &str = "victory-nvidia-play-";

/// Runs the fetcher: NVIDIA's files from NVIDIA's GitHub into `to`.
fn fetch(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let script = to.join("get-nvidia-sdks.ps1");
    std::fs::write(&script, FETCH).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && has_streamline(&to.join("Streamline").join("bin").join("x64")),
        "NVIDIA's files did not arrive (see above); the title runs without DLSS and frame generation"
    );
    Ok(())
}

/// `victory get-dlss`.
pub(crate) fn get_dlss() -> Result<()> {
    let to = nvidia_home()?;
    let _ = std::fs::remove_file(to.join("declined"));
    fetch(&to)
}

/// Asks once, at a start without NVIDIA's files, whether to fetch them.
/// `picked`: DLSS was turned on in the F1 menu, which says they are fetched at
/// the next start: they are, without asking, also after an earlier "no"
/// (players who said no and later picked DLSS in F1 saw it turn off again at
/// every start, #514).
fn offer_dlss(picked: bool) {
    let Ok(to) = nvidia_home() else { return };
    if picked {
        println!("DLSS was picked in the F1 menu: fetching NVIDIA's DLSS and frame generation files from");
        println!("github.com/NVIDIA-RTX/Streamline (NVIDIA's own, under NVIDIA's licences; about 70 MB, once).");
        let _ = std::fs::remove_file(to.join("declined"));
        if let Err(e) = fetch(&to) {
            println!("{e:#}");
        }
        return;
    }
    let declined = to.join("declined");
    if declined.exists() || !std::io::stdin().is_terminal() {
        println!("No NVIDIA files: running without DLSS and frame generation (`victory get-dlss` fetches them).");
        return;
    }
    println!("NVIDIA's DLSS and frame generation files are not on this PC yet. They are NVIDIA's own,");
    println!("under NVIDIA's licences, and come from github.com/NVIDIA-RTX/Streamline (about 70 MB, once).");
    print!("Download them now? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if answer.trim().to_ascii_lowercase().starts_with('n') {
        let _ = std::fs::create_dir_all(&to);
        let _ = std::fs::write(&declined, "asked once; `victory get-dlss` fetches them\r\n");
        println!("Not downloaded. `victory get-dlss` does it later; the title runs with its own upscaling.");
    } else if let Err(e) = fetch(&to) {
        println!("{e:#}");
    }
}

/// Runs the AMD fetcher: AMD's FSR 3 files from AMD's GitHub into `to`;
/// `upscaler`: AMD's upscaler with them (`--fsr`).
fn fetch_fsr(to: &Path, upscaler: bool) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let script = to.join("get-amd-fsr.ps1");
    std::fs::write(&script, FETCH_FSR).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .args(upscaler.then_some("-Upscaler"))
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && has_fsr(to) && (!upscaler || has_upscaler(to)),
        "AMD's files did not arrive (see above); the title runs without FSR 3 frame generation"
    );
    Ok(())
}

/// `victory get-fsr`.
pub(crate) fn get_fsr() -> Result<()> {
    let to = amd_home()?;
    let _ = std::fs::remove_file(to.join("declined"));
    fetch_fsr(&to, true)
}

/// Whether `--fsr` names no mode (off, or auto not yet said: [`fsr_auto`]).
fn fsr_off(fsr: &str) -> bool {
    matches!(fsr, "off" | "auto")
}

/// Whether a card of this name has no DLSS, so that `--fsr auto` gives it AMD's upscaler: a
/// card that is known and is no RTX (a Radeon, an Arc, a GeForce GTX). DLSS runs on every card
/// with RTX in its name (GeForce RTX, Quadro RTX, RTX A and Ada).
fn without_dlss(card: &str) -> bool {
    let card = card.trim().to_ascii_uppercase();
    !card.is_empty() && !card.contains("RTX")
}

/// What `--fsr auto` is on this PC: AMD's upscaler at quality on a card without DLSS, once
/// AMD's files are here (asked for once); off on an RTX card, and where the files are not.
/// An RX 6600's owner ran it for hours with FSR 3 frame generation (KyleS98/VIctory-Neo
/// issue 10, 30 November 2026); every mode ran here on an RTX card with DLSS left out.
fn fsr_auto(here: &Path) -> &'static str {
    let card = victory_hle::streamline::adapter_name().unwrap_or_default();
    if !without_dlss(&card) {
        return "off";
    }
    if fidelityfx_dir(here, true).is_none() {
        offer_fsr(&card, true, true);
    }
    if fidelityfx_dir(here, true).is_none() {
        return "off";
    }
    println!(
        "upscaling      this card ({card}) has no DLSS: AMD's own upscaler (FSR) at quality takes its place, and \
         --framegen 2 gives FSR 3 frame generation on it (--fsr off: the game's own upscaling, as before)"
    );
    "quality"
}

/// Asks once, at a start that would use FSR 3 without AMD's files, whether to fetch them.
/// `upscaler`: AMD's upscaler is asked for (`--fsr`), and is fetched with them; `auto`: by
/// `--fsr auto` on a card without DLSS, not by name.
fn offer_fsr(card: &str, upscaler: bool, auto: bool) {
    let Ok(to) = amd_home() else { return };
    let declined = to.join("declined");
    if declined.exists() || !std::io::stdin().is_terminal() {
        if upscaler {
            println!("No AMD upscaler file: the title's own upscaling runs, without frame generation (`victory get-fsr` fetches AMD's files).");
        } else {
            println!("No AMD FSR 3 files: frame generation stays off on this card (`victory get-fsr` fetches them).");
        }
        return;
    }
    if upscaler && auto {
        println!("This card ({card}) has no DLSS. AMD's own upscaler (FSR) can take its place: a smaller scene made");
        println!("into the full picture, and FSR 3 frame generation on it. AMD's files for it are not on this PC yet.");
    } else if upscaler {
        println!("AMD's own upscaler is chosen (--fsr), and AMD's files for it are not on this PC yet.");
    } else if card.is_empty() {
        println!("FSR 3 frame generation is chosen, and AMD's files for it are not on this PC yet.");
    } else {
        println!("This card ({card}) has no DLSS frame generation (it needs an RTX 40 or later), but AMD's");
        println!("FSR 3 frame generation runs on it (2x). AMD's files for it are not on this PC yet.");
    }
    println!("They are AMD's own, under AMD's licence, and come from github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK");
    println!("(about {} MB, once).", if upscaler { 85 } else { 30 });
    print!("Download them now? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if answer.trim().to_ascii_lowercase().starts_with('n') {
        let _ = std::fs::create_dir_all(&to);
        let _ = std::fs::write(&declined, "asked once; `victory get-fsr` fetches them\r\n");
        println!("Not downloaded. `victory get-fsr` does it later; the title runs without frame generation.");
    } else if let Err(e) = fetch_fsr(&to, upscaler) {
        println!("{e:#}");
    }
}

/// `scripts\get-mfg-unlocker.ps1`, run by Windows PowerShell.
const FETCH_MFG: &str = include_str!("../../../scripts/get-mfg-unlocker.ps1");

/// The mod's DLL, under its own name: loaded by this program (main.rs, [`load_mfg`]), not by
/// Windows in place of one of its own, so nothing is renamed or put beside the game.
const MFG_DLL: &str = "MFGUnlocker.dll";

/// Where `victory get-mfg` puts MFG Unlocker.
fn mfg_home() -> Result<PathBuf> {
    Ok(home()?.join("mfg-unlocker"))
}

/// A GeForce RTX of the 20 or 30 series ("NVIDIA GeForce RTX 3080", "... RTX 2060 SUPER"): DLSS
/// runs, DLSS Frame Generation only with MFG Unlocker.
fn older_rtx(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let Some(at) = name.find("RTX") else { return false };
    let model: String = name[at + 3..].trim_start().chars().take_while(char::is_ascii_digit).collect();
    model.len() == 4 && (model.starts_with("20") || model.starts_with("30"))
}

/// Runs the fetcher: MFG Unlocker from its author's GitHub release into `to`.
fn fetch_mfg(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let script = to.join("get-mfg-unlocker.ps1");
    std::fs::write(&script, FETCH_MFG).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && to.join(MFG_DLL).is_file(),
        "MFG Unlocker did not arrive (see above); the game runs without it"
    );
    Ok(())
}

/// `victory get-mfg`: fetches it (F1's MFG UNLOCKER turns it on).
pub(crate) fn get_mfg() -> Result<()> {
    let to = mfg_home()?;
    let _ = std::fs::remove_file(to.join("declined"));
    fetch_mfg(&to)?;
    println!("Turn it on in the game: F1, MFG UNLOCKER, ON (or `victory play --set VICTORY_MFG_UNLOCKER=1`).");
    Ok(())
}

/// Asks once, on an RTX 20 or 30 card, whether to turn MFG Unlocker on. No is the default: it is
/// someone else's mod, NVIDIA does not support what it does, and it was not tested here.
/// `true`: turned on (saved in `menu_file`, as the F1 menu would).
fn offer_mfg(card: &str, menu_file: &Path) -> bool {
    let Ok(to) = mfg_home() else { return false };
    let declined = to.join("declined");
    if declined.exists() || !std::io::stdin().is_terminal() {
        return false;
    }
    println!("This card ({card}) runs DLSS, but NVIDIA's DLSS frame generation only on RTX 40 and later.");
    println!("MFG Unlocker, someone else's mod (github.com/dashdogy/MFG-Unlocker, MIT licence, about 5 MB),");
    println!("unlocks it on RTX 20 and 30 cards. NVIDIA does not support that, and it was not tested with");
    println!("this game. On, it is downloaded now and at every start loaded by victory.exe; F1, MFG UNLOCKER");
    println!("turns it off again. Off, the game uses AMD's FSR 3 frame generation (2x) on this card.");
    print!("Turn MFG Unlocker on? [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    let _ = std::fs::create_dir_all(&to);
    if !answer.trim().to_ascii_lowercase().starts_with('y') {
        let _ = std::fs::write(&declined, "asked once; F1, MFG UNLOCKER turns it on\r\n");
        println!("Left off. F1, MFG UNLOCKER turns it on later.");
        return false;
    }
    let mut text = std::fs::read_to_string(menu_file).unwrap_or_default();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push_str("\r\n");
    }
    text.push_str("VICTORY_MFG_UNLOCKER=1\r\n");
    if let Err(e) = std::fs::write(menu_file, text) {
        println!("Could not save the choice ({e}); on for this start only.");
    }
    true
}

/// With MFG Unlocker on: the DLL, fetched first where it is missing (no question: turning it on
/// was the choice). `None`: not there (the reason said).
fn mfg_dll() -> Option<PathBuf> {
    let to = mfg_home().ok()?;
    let dll = to.join(MFG_DLL);
    if !dll.is_file() {
        println!("MFG UNLOCKER is on and not on this PC yet: downloading it.");
        if let Err(e) = fetch_mfg(&to) {
            println!("{e:#}");
            return None;
        }
    }
    Some(dll)
}

/// Loads MFG Unlocker (`VICTORY_MFG_UNLOCKER_DLL`, set by [`prepare`] with the option on) into
/// this process, before the layer makes its device or loads Streamline: it wraps NVIDIA's frame
/// generation from there, as it would loaded by Windows in place of `winmm.dll`. It writes its
/// own logs and settings (`RTXMFG-...`) beside the program; Backspace opens its menu.
pub(crate) fn load_mfg() {
    let Some(dll) = std::env::var_os("VICTORY_MFG_UNLOCKER_DLL").filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return;
    };
    match victory_hle::streamline::load_mod("MFG Unlocker (F1, MFG UNLOCKER)", &dll) {
        Ok(()) => println!("MFG Unlocker loaded ({}). Backspace opens its menu.", dll.display()),
        Err(code) => println!("MFG Unlocker did not load (Windows error {code}): running without it."),
    }
}

/// `D3D12` beside this program: where Windows looks for Microsoft's newer
/// Direct3D 12 runtime (main.rs's `D3D12SDKPath`).
fn d3d12_dir() -> Result<PathBuf> {
    let program = std::env::current_exe().context("this program's own path")?;
    Ok(program.parent().map(Path::to_path_buf).unwrap_or_default().join("D3D12"))
}

/// The highest shader model the default GPU runs, asked by a process of our
/// own (`victory shader-model`: a process keeps the first Direct3D 12 runtime
/// it loads, and this one is yet to choose). `None`: no answer.
fn shader_model() -> Option<(u32, u32)> {
    let program = std::env::current_exe().ok()?;
    let out = std::process::Command::new(program)
        .arg("shader-model")
        .env_remove("VICTORY_LOG_FILE")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (major, minor) = text.lines().rev().find_map(|l| l.trim().split_once('.'))?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Runs the fetcher: Microsoft's D3D12Core.dll from nuget.org into `to`.
fn fetch_d3d12(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {} (beside victory.exe)", to.display()))?;
    let script = std::env::temp_dir().join(format!("victory-get-d3d12-{}.ps1", std::process::id()));
    std::fs::write(&script, FETCH_D3D12).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && to.join("D3D12Core.dll").is_file(),
        "Microsoft's Direct3D 12 runtime did not arrive (see above)"
    );
    Ok(())
}

/// `victory get-d3d12`.
pub(crate) fn get_d3d12() -> Result<()> {
    fetch_d3d12(&d3d12_dir()?)
}

/// Makes sure the GPU runs the translated shaders' model (6.6) before the
/// title starts: where Windows' own Direct3D 12 does not (Windows 10),
/// Microsoft's newer runtime is fetched beside this program, after asking.
/// Below 6.6 every pipeline is refused and the title closes within seconds,
/// so a start that still cannot run it stops here, saying why.
///
/// On Windows 10 the runtime is fetched even where its own reports 6.6 or
/// more (an up-to-date driver says 6.8): Windows 10's own Direct3D 12
/// refuses the root signatures the translated shaders need (descriptor
/// heaps indexed directly), and the title closed a second after its first
/// frame (2026-11-27, Windows 10 21H2 LTSC with an RTX 4060, issue #290;
/// #123 and discussion #186 found the same refusal).
///
/// Under Wine and Proton nothing is checked or fetched: Wine says Windows 10,
/// but its Direct3D 12 is vkd3d-proton, which never loads Microsoft's
/// D3D12Core.dll and takes those root signatures (and the fetcher needs a
/// PowerShell that Proton does not have, so it asked at every start).
fn check_shader_model() -> Result<()> {
    if crate::on_wine() {
        return Ok(());
    }
    let needed = victory_hle::streamline::SHADER_MODEL_NEEDED;
    let Some(found) = shader_model() else { return Ok(()) };
    let to = d3d12_dir()?;
    let had = to.join("D3D12Core.dll").is_file();
    let windows_10 = !had && crate::windows_build().is_some_and(|build| build < 22000);
    if found >= needed && !windows_10 {
        return Ok(());
    }
    if !had {
        if found < needed {
            println!("This PC's Direct3D 12 runs shader model {}.{}, and the game's translated shaders need 6.6.", found.0, found.1);
            println!("Windows 10's own Direct3D 12 stops at 6.5; Microsoft's newer runtime (the D3D12 Agility SDK)");
            println!("runs 6.6.");
        } else {
            println!("This is Windows 10: its own Direct3D 12 refuses root signatures the game's translated shaders");
            println!("need, and the game would close at the start. Microsoft's newer runtime (the D3D12 Agility SDK)");
            println!("takes them.");
        }
        println!("It is Microsoft's own, under Microsoft's licence, from nuget.org (about 22 MB, once),");
        println!("and goes into {}.", to.display());
        let yes = if std::io::stdin().is_terminal() {
            print!("Download it now? [Y/n] ");
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            let _ = std::io::stdin().read_line(&mut answer);
            !answer.trim().to_ascii_lowercase().starts_with('n')
        } else {
            true
        };
        if yes {
            match fetch_d3d12(&to) {
                Ok(()) => {
                    // This process is yet to load Direct3D 12: it asks for the file now there.
                    crate::match_d3d12_core();
                    match shader_model() {
                        Some(now) if now >= needed => {
                            println!("Shader model {}.{} with Microsoft's runtime. Starting the game.", now.0, now.1);
                            return Ok(());
                        }
                        now => {
                            let now = now.unwrap_or(found);
                            println!("With Microsoft's runtime the GPU still runs shader model {}.{}.", now.0, now.1);
                        }
                    }
                }
                Err(e) => println!("{e:#}"),
            }
        }
    }
    if found >= needed {
        println!("Starting with Windows 10's own Direct3D 12: the game may close at the start.");
        println!("`victory get-d3d12` fetches Microsoft's newer runtime later.");
        return Ok(());
    }
    let now = shader_model().unwrap_or(found);
    anyhow::bail!(
        "this PC's Direct3D 12 runs shader model {}.{}, and the game needs 6.6: every shader would be \
         refused and the game would close at once. {}",
        now.0,
        now.1,
        if to.join("D3D12Core.dll").is_file() {
            "Microsoft's newer runtime is in place (D3D12 beside victory.exe), so it is the graphics \
             driver: update it, or use Windows 11"
        } else {
            "`victory get-d3d12` fetches Microsoft's newer runtime into D3D12 beside victory.exe; \
             or use Windows 11"
        }
    )
}

/// DLLs beside this program under the names of Windows' own that it loads (a
/// mod's proxy: MFG Unlocker as `winmm.dll` unlocks DLSS Frame Generation on
/// RTX 20 and 30 cards), for the log: a report then says what else ran.
fn mod_dlls(here: &Path) -> Vec<String> {
    const NAMES: [&str; 7] = ["winmm.dll", "version.dll", "dxgi.dll", "d3d12.dll", "xinput1_4.dll", "dinput8.dll", "winhttp.dll"];
    NAMES.iter().filter(|n| here.join(n).is_file()).map(|n| (*n).to_owned()).collect()
}

/// How long the first start of a new victory.exe plays before it restarts,
/// counted from the first frame of the game's world (100 draws or more).
const WARMUP_SECONDS: u32 = 10;

/// The file that says this victory.exe (its bytes) had its warm-up start:
/// `%LOCALAPPDATA%\victory\warmed\<hash>`. `None`: the exe could not be read.
fn warmup_mark(home: &Path, program: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(program).ok()?;
    let hash = blake3::hash(&bytes).to_hex();
    Some(home.join("warmed").join(&hash.as_str()[..16]))
}

/// What a start needs once its settings are in the environment.
pub(crate) struct Ready {
    pub(crate) exe: PathBuf,
    pub(crate) series_s: bool,
}

/// Finds the title, puts the settings into the environment and names the
/// log file (`VICTORY_LOG_FILE`). Called first thing, before any thread of
/// ours is started and before logging is set up.
pub(crate) fn prepare(o: &Play) -> Result<Ready> {
    let program = std::env::current_exe().context("this program's own path")?;
    let here = program.parent().map(Path::to_path_buf).unwrap_or_default();
    let exe = match &o.exe {
        Some(exe) => exe.clone(),
        None => [here.join(GAME), PathBuf::from(GAME)].into_iter().find(|p| p.is_file()).with_context(|| {
            format!(
                "no {GAME} beside this program ({}): put the program into your own dump's folder, \
                 or name the title's executable (`victory play <path to {GAME}>`)",
                here.display()
            )
        })?,
    };
    anyhow::ensure!(exe.is_file(), "no {}", exe.display());
    let exe =
        std::fs::canonicalize(&exe).map_or(exe, |canonical| without_verbatim_prefix(&canonical));

    check_shader_model()?;

    // `--fsr auto`: said once, here; from here on the options name a mode or off.
    let said;
    let o = if o.fsr == "auto" {
        said = Play { fsr: fsr_auto(&here).to_owned(), ..o.clone() };
        &said
    } else {
        o
    };

    let home = home()?;
    std::fs::create_dir_all(&home).with_context(|| format!("creating {}", home.display()))?;
    let menu_file = home.join("victory-settings.txt");
    let menu = parse_menu(&std::fs::read_to_string(&menu_file).unwrap_or_default());
    let picked = menu.iter().rev().find(|(k, _)| k == "VICTORY_MENU_DLSS").map(|(_, v)| v.as_str());
    let (planned, _) = settings(o, &menu, Some(Path::new(".")));
    let uses_pc_fsr = planned.get("VICTORY_PC_FSR").is_some_and(|v| v == "1");
    if !uses_pc_fsr && planned.contains_key("VICTORY_DLSS") && streamline_dir(&here).is_none() {
        offer_dlss(picked.is_some_and(|d| DLSS_MODES.contains(&d)));
    }
    let streamline = streamline_dir(&here);
    let (mut s, series_s) = settings(o, &menu, streamline.as_deref());
    if scene(o, &menu).3 {
        println!(
            "note           the Series S profile with the scene as large as the picture (DLSS's dlaa, --fsr native, \
             F1's 1920x1080) stops the title at its start: quality (1280x720) is used in its place \
             (--set VICTORY_S_FULL_SCENE=1: as asked all the same)"
        );
    }
    // Mouse and keyboard (F1, MOUSE AND KEYBOARD; ItsMK1/VIctory-MnK-patches, GPL-3.0): the
    // bindings in `bindings.ini` here, written with the defaults the first time; a
    // VICTORY_MNK_BINDINGS already set (--set) names another file.
    if s.get("VICTORY_MNK").is_some_and(|v| v == "1") && !s.contains_key("VICTORY_MNK_BINDINGS") {
        let file = home.join("bindings.ini");
        if !file.is_file() {
            let _ = std::fs::write(&file, MNK_BINDINGS);
        }
        if file.is_file() {
            println!("mouse/keyboard on: keys and sensitivity in {}", file.display());
            s.insert("VICTORY_MNK_BINDINGS".to_owned(), file.to_string_lossy().into_owned());
        }
    }
    // FSR 3 made ready: AMD's files, asked for only where they would be used (FSR 3 chosen,
    // or a card without DLSS Frame Generation).
    if s.contains_key("VICTORY_FSR_FRAMEGEN") || uses_pc_fsr {
        if uses_pc_fsr && !fsr_off(&o.fsr) && fidelityfx_dir(&here, true).is_none() {
            offer_fsr("", true, false);
        } else if !uses_pc_fsr && fidelityfx_dir(&here, false).is_none() {
            let chosen = s.get("VICTORY_MENU_FG_TYPE").is_some_and(|t| matches!(t.as_str(), "fsr" | "fsr4"));
            let card = victory_hle::streamline::adapter_name().unwrap_or_default();
            if chosen || !victory_hle::streamline::dlss_framegen_card(&card) {
                offer_fsr(if chosen { "" } else { &card }, false, false);
            }
        }
        if let Some(dir) = fidelityfx_dir(&here, uses_pc_fsr).or_else(|| fidelityfx_dir(&here, false)) {
            s.insert("VICTORY_FIDELITYFX_DIR".to_owned(), dir.to_string_lossy().into_owned());
        }
    }
    // MFG Unlocker (F1, MFG UNLOCKER): DLSS frame generation on RTX 20 and 30 cards. Asked once
    // on such a card with DLSS on, where the choice was never made and no mod DLL is beside us.
    let mods = mod_dlls(&here);
    if s.contains_key("VICTORY_DLSS")
        && !menu.iter().any(|(k, _)| k == "VICTORY_MFG_UNLOCKER")
        && !s.contains_key("VICTORY_MFG_UNLOCKER")
        && mods.is_empty()
        && let Some(card) = victory_hle::streamline::adapter_name().filter(|c| older_rtx(c))
        && offer_mfg(&card, &menu_file)
    {
        s.insert("VICTORY_MFG_UNLOCKER".to_owned(), "1".to_owned());
    }
    if s.get("VICTORY_MFG_UNLOCKER").is_some_and(|v| v == "1")
        && let Some(dll) = mfg_dll()
    {
        s.insert("VICTORY_MFG_UNLOCKER_DLL".to_owned(), dll.to_string_lossy().into_owned());
    }
    // The first start of this victory.exe (no mark for its bytes yet): the game plays a little
    // and starts again by itself (crates\victory-gpu\src\host\menu.rs, `warmup`), since a new
    // exe's first run stays at about 14 fps. `--set VICTORY_WARMUP_RESTART=0`: not done.
    // Only with DLSS Frame Generation ready or on: its swap chain (Streamline's) is what held
    // a first run at 14 fps (#515, #574); without it a first run plays at full speed.
    if !s.contains_key("VICTORY_WARMUP_RESTART")
        && s.get("VICTORY_FRAMEGEN").is_some_and(|v| v == "1")
        && let Some(mark) = warmup_mark(&home, &program)
        && !mark.exists()
    {
        println!("First start of this version of victory.exe: the game restarts by itself {WARMUP_SECONDS} seconds after it");
        println!("loads into the game (press A at the title screen), once (a new version's first run otherwise stays at about 14 fps).");
        s.insert("VICTORY_WARMUP_RESTART".to_owned(), WARMUP_SECONDS.to_string());
        s.insert("VICTORY_WARMUP_MARK".to_owned(), mark.to_string_lossy().into_owned());
    }
    // Where the menu saves, and how it starts the title again: with this start's options.
    s.insert("VICTORY_MENU_FILE".to_owned(), menu_file.to_string_lossy().into_owned());
    s.insert("VICTORY_MENU_PLAY".to_owned(), program.to_string_lossy().into_owned());
    s.insert("VICTORY_MENU_ARGS".to_owned(), restart_args(o, &exe));
    let log = log_file(&home.join("logs"))?;
    let console = if series_s { "series-s" } else { "series-x" };
    let line: Vec<String> = s.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let mods_line = if mods.is_empty() {
        String::new()
    } else {
        println!("Beside this program, loaded in its place by Windows: {} (a mod, e.g. MFG Unlocker).", mods.join(", "));
        format!("# beside victory.exe (mods, loaded instead of Windows' own): {}\n", mods.join(" "))
    };
    std::fs::write(&log, format!("# console={console} build=release switches: {}\n{mods_line}", line.join(" ")))
        .with_context(|| format!("writing {}", log.display()))?;
    println!("Log: {}", log.display());
    s.insert("VICTORY_LOG_FILE".to_owned(), log.to_string_lossy().into_owned());

    let leftover: Vec<String> = std::env::vars_os()
        .filter_map(|(k, _)| k.into_string().ok())
        .filter(|k| k.starts_with("VICTORY_") && !KEPT.contains(&k.as_str()))
        .collect();
    // SAFETY: the first thing this process does: no other thread of ours runs yet.
    unsafe {
        for k in leftover {
            std::env::remove_var(k);
        }
        for (k, v) in &s {
            std::env::set_var(k, v);
        }
    }
    Ok(Ready { exe, series_s })
}

/// A PowerShell word holding `text` as it is.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The arguments the warm-up and the F1 menu's restarts start the title
/// again with (`VICTORY_MENU_ARGS`, after `& '<victory.exe>'` in PowerShell):
/// this start's own options, so those given on the command line (`--series-s`,
/// `--dlss`, `--framegen`, `--set` ...) are kept. Values saved in the F1 menu
/// still win over them, as at every start. A preload is not asked again.
fn restart_args(o: &Play, exe: &Path) -> String {
    let mut args = vec!["play".to_owned(), quoted(&exe.to_string_lossy())];
    if o.series_s {
        args.push("--series-s".to_owned());
    }
    if o.s_1440 {
        args.push("--s-1440".to_owned());
    }
    args.extend(["--res".to_owned(), quoted(&o.res), "--dlss".to_owned(), quoted(&o.dlss)]);
    if let Some(x) = o.framegen {
        args.extend(["--framegen".to_owned(), x.to_string()]);
    }
    if o.framegen_ready && !o.no_framegen_ready {
        args.push("--framegen-ready".to_owned());
    }
    args.extend(["--fg-type".to_owned(), quoted(&o.fg_type), "--fps".to_owned(), o.fps.to_string()]);
    if o.fsr != "auto" {
        args.extend(["--fsr".to_owned(), quoted(&o.fsr)]);
    }
    if o.texture_max > 0 {
        args.extend(["--texture-max".to_owned(), o.texture_max.to_string()]);
    }
    if o.native_mouse {
        args.push("--native-mouse".to_owned());
    }
    if let Some(keys) = &o.keys {
        args.extend(["--keys".to_owned(), quoted(keys)]);
    }
    if o.smooth {
        args.push("--smooth".to_owned());
    }
    if o.low_memory {
        args.push("--low-memory".to_owned());
    }
    if o.keep_memory {
        args.push("--keep-memory".to_owned());
    }
    if let Some(mb) = o.card_mb {
        args.extend(["--card-mb".to_owned(), mb.to_string()]);
    }
    for more in &o.more {
        args.extend(["--set".to_owned(), quoted(more)]);
    }
    args.join(" ")
}

/// After a start that went wrong in a window of its own (a double click):
/// the text stays until a key is pressed.
pub(crate) fn hold_window() {
    if std::io::stdin().is_terminal() {
        print!("Press Enter to close this window.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Play {
        Play {
            exe: None,
            series_s: false,
            s_1440: false,
            res: "1440".to_owned(),
            dlss: "quality".to_owned(),
            framegen: None,
            framegen_ready: false,
            no_framegen_ready: false,
            fg_type: "auto".to_owned(),
            fsr: "auto".to_owned(),
            texture_max: 0,
            fps: 1000,
            native_mouse: false,
            keys: None,
            smooth: false,
            low_memory: false,
            keep_memory: false,
            card_mb: Some(0),
            more: Vec::new(),
            preload: false,
        }
    }

    #[test]
    fn a_card_with_little_memory_starts_with_its_own_settings_and_set_still_wins() {
        let get = |s: &BTreeMap<String, String>, k: &str| s.get(k).cloned();
        let mut o = options();
        o.series_s = true;
        o.dlss = "off".to_owned();
        // Not looked for (or a card with memory enough): the defaults.
        let (plain, _) = settings(&o, &[], None);
        assert_eq!(get(&plain, "VICTORY_TEXTURE_POOL").as_deref(), Some("1"));
        assert_eq!(get(&plain, "VICTORY_SLOT_EVICT"), None);
        o.card_mb = Some(24_000);
        assert_eq!(settings(&o, &[], None).0, plain);
        // An 8 GB card.
        o.card_mb = Some(8_100);
        let (s, _) = settings(&o, &[], None);
        assert_eq!(get(&s, "VICTORY_TEXTURE_POOL").as_deref(), Some("0"));
        assert_eq!(get(&s, "VICTORY_SLOT_EVICT").as_deref(), Some("1"));
        assert_eq!(get(&s, "VICTORY_ALLOCATOR_TRIM").as_deref(), Some("1"));
        assert_eq!(get(&s, "VICTORY_CARD_ROOM_FOR_TARGETS_MB").as_deref(), Some("256"));
        assert_eq!(get(&s, "VICTORY_TEXTURE_ROOM_PERCENT").as_deref(), Some("94"));
        // Series X keeps more back for its larger targets.
        o.series_s = false;
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_CARD_ROOM_FOR_TARGETS_MB").as_deref(), Some("768"));
        // With frame generation the card's fifth for it stays free.
        o.dlss = "performance".to_owned();
        o.framegen = Some(2);
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        assert_eq!(get(&s, "VICTORY_TEXTURE_ROOM_PERCENT").as_deref(), Some("80"));
        assert_eq!(get(&s, "VICTORY_TEXTURE_POOL").as_deref(), Some("0"));
        // --set and the saved menu still win.
        o.more = vec!["VICTORY_TEXTURE_POOL=1".to_owned()];
        let (s, _) = settings(&o, &parse_menu("VICTORY_SLOT_EVICT=0\r\n"), Some(Path::new("x")));
        assert_eq!(get(&s, "VICTORY_TEXTURE_POOL").as_deref(), Some("1"));
        assert_eq!(get(&s, "VICTORY_SLOT_EVICT").as_deref(), Some("0"));
        // And the options are kept over a restart.
        o.smooth = true;
        let line = restart_args(&o, Path::new("x.exe"));
        assert!(line.contains("--smooth") && line.contains("--card-mb 8100"), "{line}");
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_PACE").as_deref(), Some("1"));
        // Low-memory mode is the layer's to choose by the memory installed unless one of the
        // two options says.
        assert!(!line.contains("--keep-memory") && !line.contains("--low-memory"), "{line}");
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_LOW_MEMORY"), None);
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_TRIM_SET_MB"), None);
        o.low_memory = true;
        assert!(restart_args(&o, Path::new("x.exe")).contains("--low-memory"));
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_LOW_MEMORY").as_deref(), Some("1"));
        (o.low_memory, o.keep_memory) = (false, true);
        assert!(restart_args(&o, Path::new("x.exe")).contains("--keep-memory"));
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_LOW_MEMORY").as_deref(), Some("0"));
        o.more.push("VICTORY_LOW_MEMORY=1".to_owned());
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_LOW_MEMORY").as_deref(), Some("1"));
    }

    #[test]
    fn a_restart_keeps_the_options_of_the_command_line() {
        use clap::Parser;
        #[derive(clap::Parser)]
        struct Line {
            #[command(flatten)]
            play: Play,
        }
        let exe = Path::new(r"C:\Games\GTA VI's\game_scarlett_master.exe");
        let first = [
            "x", "--series-s", "--dlss", "performance", "--framegen", "2", "--fg-type", "dlss", "--set", "VICTORY_MFG_UNLOCKER=1", "--set",
            "VICTORY_X=a b", "--preload",
        ];
        let o = Line::try_parse_from(first).unwrap().play;
        let args = restart_args(&o, exe);
        assert_eq!(
            args,
            r"play 'C:\Games\GTA VI''s\game_scarlett_master.exe' --series-s --res '1440' --dlss 'performance' --framegen 2 --fg-type 'dlss' --fps 1000 --set 'VICTORY_MFG_UNLOCKER=1' --set 'VICTORY_X=a b'"
        );
        // Read back as PowerShell reads it: the same options again, and no preload.
        let mut words: Vec<String> = Vec::new();
        let (mut word, mut open, mut chars) = (String::new(), false, args.chars().peekable());
        while let Some(c) = chars.next() {
            match c {
                '\'' if open && chars.peek() == Some(&'\'') => {
                    word.push('\'');
                    chars.next();
                }
                '\'' => open = !open,
                ' ' if !open => words.push(std::mem::take(&mut word)),
                _ => word.push(c),
            }
        }
        words.push(word);
        assert_eq!(words[1], exe.to_string_lossy());
        let again = Line::try_parse_from(std::iter::once("x".to_owned()).chain(words.into_iter().skip(2))).unwrap().play;
        assert_eq!(restart_args(&again, exe), args);
        assert!(o.preload && !again.preload);
        let plain = Line::try_parse_from(["x"]).unwrap().play;
        assert_eq!(
            restart_args(&plain, exe),
            r"play 'C:\Games\GTA VI''s\game_scarlett_master.exe' --res '1440' --dlss 'quality' --fg-type 'auto' --fps 1000"
        );
    }

    #[test]
    fn the_verbatim_prefix_goes_and_a_share_keeps_its_server() {
        let plain = |p: &str| without_verbatim_prefix(Path::new(p));
        assert_eq!(
            plain(r"\\?\C:\Games\GTA6\game_scarlett_master.exe"),
            Path::new(r"C:\Games\GTA6\game_scarlett_master.exe")
        );
        // What `canonicalize` gives a title on a network share or mapped drive: still a share.
        assert_eq!(
            plain(r"\\?\UNC\nas\games\GTA6\game_scarlett_master.exe"),
            Path::new(r"\\nas\games\GTA6\game_scarlett_master.exe")
        );
        assert_eq!(
            plain(r"D:\dump\game_scarlett_master.exe"),
            Path::new(r"D:\dump\game_scarlett_master.exe")
        );
    }

    #[test]
    fn a_plain_start_is_the_launchers() {
        let dir = Path::new(r"C:\nvidia");
        let (s, series_s) = settings(&options(), &[], Some(dir));
        assert!(!series_s);
        for (k, v) in SETTINGS {
            assert_eq!(s.get(*k).map(String::as_str), Some(*v), "{k}");
        }
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!(get("VICTORY_NATIVE_1440P"), Some("1"));
        assert_eq!((get("VICTORY_DLSS"), get("VICTORY_DLSS_MODE")), (Some("1"), Some("quality")));
        assert_eq!(get("VICTORY_STREAMLINE_DIR"), Some(r"C:\nvidia"));
        // frame generation off and not made ready: no swap chain of Streamline's, no memory held back
        assert!(!s.contains_key("VICTORY_FRAMEGEN") && !s.contains_key("VICTORY_FRAMEGEN_X"));
        assert!(!s.contains_key("VICTORY_FSR_FRAMEGEN") && !s.contains_key("VICTORY_TEXTURE_ROOM_PERCENT"));
        // ready, off, with a little memory held back for it, when asked
        let mut o = options();
        o.framegen_ready = true;
        let (s, _) = settings(&o, &[], Some(dir));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VICTORY_FRAMEGEN"), get("VICTORY_FRAMEGEN_X")), (Some("1"), Some("0")));
        assert_eq!(get("VICTORY_TEXTURE_ROOM_PERCENT"), Some("86"));
        assert_eq!(get("VICTORY_FRAME_INTERVAL_US"), Some("1000"));
        assert_eq!((get("VICTORY_MENU_DLSS"), get("VICTORY_MENU_FRAMEGEN")), (Some("quality"), Some("0")));
        assert_eq!((get("VICTORY_MENU_CONSOLE"), get("VICTORY_MENU_FPS")), (Some("series-x"), Some("1000")));
    }

    #[test]
    fn without_nvidias_files_there_is_no_dlss() {
        let (s, _) = settings(&options(), &[], None);
        let get = |k: &str| s.get(k).map(String::as_str);
        assert!(!s.contains_key("VICTORY_DLSS") && !s.contains_key("VICTORY_FRAMEGEN"));
        assert_eq!(get("VICTORY_MENU_DLSS"), Some("off"));
        // nor FSR 3 frame generation, off and not made ready
        assert!(!s.contains_key("VICTORY_FSR_FRAMEGEN") && !s.contains_key("VICTORY_FRAMEGEN_X"));
        assert!(!s.contains_key("VICTORY_TEXTURE_ROOM_PERCENT"));
        assert_eq!(get("VICTORY_MENU_FG_TYPE"), Some("auto"));
        // nor when asked: made ready without DLSS, the title's own FidelityFX check stopped the
        // game (#331, #459)
        let mut o = options();
        o.framegen_ready = true;
        let (s, _) = settings(&o, &[], None);
        assert!(!s.contains_key("VICTORY_FSR_FRAMEGEN") && !s.contains_key("VICTORY_FRAMEGEN_X"));
    }

    #[test]
    fn fsr_auto_is_for_cards_without_dlss_and_is_off_until_it_is_said() {
        for card in ["AMD Radeon RX 6600", "Intel(R) Arc(TM) A770 Graphics", "NVIDIA GeForce GTX 1660 SUPER"] {
            assert!(without_dlss(card), "{card}");
        }
        for card in ["NVIDIA GeForce RTX 3090 Ti", "NVIDIA RTX A4000", "Quadro RTX 5000", "", "  "] {
            assert!(!without_dlss(card), "{card}");
        }
        // Not said yet (the tests, a plan before the files are looked for): as off.
        let mut o = options();
        o.fsr = "auto".to_owned();
        let (auto, _) = settings(&o, &[], Some(Path::new("x")));
        o.fsr = "off".to_owned();
        assert_eq!(auto, settings(&o, &[], Some(Path::new("x"))).0);
        assert_eq!(auto.get("VICTORY_PC_FSR"), None);
        // A restart from the menu carries a mode that was named, and leaves auto to be said again.
        o.fsr = "auto".to_owned();
        assert!(!restart_args(&o, Path::new("x.exe")).contains("--fsr"));
        o.fsr = "off".to_owned();
        assert!(restart_args(&o, Path::new("x.exe")).contains("--fsr"));
    }

    #[test]
    fn a_card_with_little_memory_keeps_no_texture_over_1024_texels_unless_told() {
        let get = |s: &BTreeMap<String, String>, k: &str| s.get(k).cloned();
        let mut o = options();
        o.card_mb = Some(8100);
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_TEXTURE_MAX").as_deref(), Some("1024"));
        o.texture_max = 2048;
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_TEXTURE_MAX").as_deref(), Some("2048"));
        o.texture_max = 0;
        o.more = vec!["VICTORY_TEXTURE_MAX=0".to_owned()];
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_TEXTURE_MAX").as_deref(), Some("0"));
        o.more.clear();
        o.card_mb = Some(24_000);
        assert_eq!(get(&settings(&o, &[], None).0, "VICTORY_TEXTURE_MAX"), None);
    }

    #[test]
    fn the_series_s_profile_is_not_given_a_scene_as_large_as_its_picture() {
        let get = |s: &BTreeMap<String, String>, k: &str| s.get(k).cloned();
        let mode = |o: &Play, menu: &[(String, String)], dir: Option<&Path>| get(&settings(o, menu, dir).0, "VICTORY_DLSS_MODE");
        let x = Some(Path::new("x"));
        // DLSS's dlaa: quality, and the menu shows 720.
        let mut o = options();
        (o.series_s, o.dlss) = (true, "dlaa".to_owned());
        assert!(scene(&o, &[]).3);
        let (s, _) = settings(&o, &[], x);
        assert_eq!(get(&s, "VICTORY_DLSS_MODE").as_deref(), Some("quality"));
        assert_eq!(get(&s, "VICTORY_MENU_S_RES").as_deref(), Some("720"));
        // The menu's saved 1920x1080 row, whatever the option says.
        o.dlss = "performance".to_owned();
        let menu = parse_menu("VICTORY_MENU_S_RES=1080\r\n");
        assert!(scene(&o, &menu).3);
        assert_eq!(mode(&o, &menu, x).as_deref(), Some("quality"));
        // AMD's upscaler at native: quality too.
        o.fsr = "native".to_owned();
        assert!(scene(&o, &[]).3);
        assert_eq!(mode(&o, &[], None).as_deref(), Some("quality"));
        // Asked for all the same (`--set VICTORY_S_FULL_SCENE=1`): as asked.
        o.more = vec!["VICTORY_S_FULL_SCENE=1".to_owned()];
        assert!(!scene(&o, &[]).3);
        assert_eq!(mode(&o, &[], None).as_deref(), Some("dlaa"));
        o.more.clear();
        // Other modes, and the Series X profile at dlaa or native, are left as asked.
        o.fsr = "performance".to_owned();
        assert!(!scene(&o, &[]).3);
        assert_eq!(mode(&o, &[], None).as_deref(), Some("performance"));
        let mut o = options();
        o.fsr = "native".to_owned();
        assert!(!scene(&o, &[]).3);
        assert_eq!(mode(&o, &[], None).as_deref(), Some("dlaa"));
        (o.fsr, o.dlss) = ("off".to_owned(), "dlaa".to_owned());
        assert!(!scene(&o, &[]).3);
        assert_eq!(mode(&o, &[], x).as_deref(), Some("dlaa"));
    }

    #[test]
    fn amd_s_upscaler_takes_dlss_s_place_and_fsr_3_frame_generation_needs_no_dlss() {
        let mut o = options();
        o.fsr = "performance".to_owned();
        o.framegen = Some(2);
        // With NVIDIA's files there too: DLSS is not asked for.
        for streamline in [None, Some(Path::new("."))] {
            let (s, _) = settings(&o, &[], streamline);
            let get = |k: &str| s.get(k).map(String::as_str);
            assert_eq!((get("VICTORY_PC_FSR"), get("VICTORY_DLSS_MODE")), (Some("1"), Some("performance")));
            assert_eq!((get("VICTORY_FSR_FRAMEGEN"), get("VICTORY_FRAMEGEN_X")), (Some("1"), Some("2")));
            assert!(!s.contains_key("VICTORY_DLSS") && !s.contains_key("VICTORY_FRAMEGEN"));
            assert_eq!((get("VICTORY_MENU_DLSS"), get("VICTORY_MENU_FRAMEGEN")), (Some("off"), Some("2")));
        }
        // Native: the scene at the picture's size. Without frame generation asked: the upscaler alone.
        o.fsr = "native".to_owned();
        o.framegen = None;
        let (s, _) = settings(&o, &[], None);
        assert_eq!(s["VICTORY_DLSS_MODE"], "dlaa");
        assert!(s.contains_key("VICTORY_PC_FSR") && !s.contains_key("VICTORY_FSR_FRAMEGEN"));
        // DLSS frame generation chosen: there is none without DLSS.
        o.framegen = Some(2);
        o.fg_type = "dlss".to_owned();
        assert!(!settings(&o, &[], None).0.contains_key("VICTORY_FSR_FRAMEGEN"));
        // Auto not yet said, as the options start (off on an RTX card): nothing of it.
        assert!(!settings(&options(), &[], Some(Path::new("."))).0.contains_key("VICTORY_PC_FSR"));
        let again = restart_args(&o, Path::new("game.exe"));
        assert!(again.contains("--fsr") && again.contains("native"), "{again}");
        assert!(!restart_args(&options(), Path::new("game.exe")).contains("--fsr"));
    }

    #[test]
    fn experimental_fsr4_uses_pc_upscaling_without_streamline() {
        let mut options = options();
        options.fg_type = "fsr4".to_owned();
        options.framegen = Some(2);
        let (settings, _) = settings(&options, &[], None);
        assert_eq!(settings["VICTORY_PC_FSR"], "1");
        assert_eq!(settings["VICTORY_FSR_FRAMEGEN"], "4");
        assert_eq!(settings["VICTORY_DLSS_MODE"], "quality");
        assert_eq!(settings["VICTORY_MENU_FRAMEGEN"], "2");
        assert!(!settings.contains_key("VICTORY_DLSS"));
        assert!(!settings.contains_key("VICTORY_FRAMEGEN"));
    }

    #[test]
    fn fsr_chosen_leaves_dlss_frame_generation_unasked() {
        let mut o = options();
        o.framegen = Some(3);
        let menu = parse_menu("VICTORY_MENU_FG_TYPE=fsr\r\n");
        let (s, _) = settings(&o, &menu, Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VICTORY_DLSS"), get("VICTORY_FRAMEGEN")), (Some("1"), None));
        assert_eq!((get("VICTORY_FSR_FRAMEGEN"), get("VICTORY_FRAMEGEN_X")), (Some("1"), Some("3")));
        assert_eq!((get("VICTORY_MENU_FG_TYPE"), get("VICTORY_MENU_FRAMEGEN")), (Some("fsr"), Some("3")));
        // dlss: no FSR 3
        o.fg_type = "dlss".to_owned();
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        assert_eq!((s.get("VICTORY_FRAMEGEN").map(String::as_str), s.get("VICTORY_FSR_FRAMEGEN")), (Some("1"), None));
    }

    #[test]
    fn what_the_menu_saved_goes_over_the_options() {
        let menu = parse_menu(
            "# Saved by the F1 menu\r\nVICTORY_MENU_FRAMEGEN=6\r\nVICTORY_MENU_CONSOLE=series-s\r\n\
             VICTORY_MENU_DLSS=performance\r\nVICTORY_MENU_FPS=60\r\nVICTORY_BVH_BUILDER=\r\n\
             VICTORY_AMBIENT=0.5\r\nVICTORY_EARLY_DEPTH=\r\nnot a setting=1\r\n",
        );
        let (s, series_s) = settings(&options(), &menu, Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert!(series_s);
        // the Series S profile has no picture size of its own
        assert_eq!(get("VICTORY_NATIVE_1440P"), None);
        assert_eq!((get("VICTORY_DLSS_MODE"), get("VICTORY_FRAMEGEN_X")), (Some("performance"), Some("6")));
        assert_eq!(get("VICTORY_TEXTURE_ROOM_PERCENT"), Some("80"));
        assert_eq!(get("VICTORY_FRAME_INTERVAL_US"), Some("16667"));
        // a switch with a value is set, an empty one unset; the menu's own choices are not switches
        assert_eq!((get("VICTORY_AMBIENT"), get("VICTORY_EARLY_DEPTH")), (Some("0.5"), None));
        assert_eq!(get("VICTORY_BVH_BUILDER"), None);
        assert_eq!(get("VICTORY_MENU_FRAMEGEN"), Some("6"));
    }

    #[test]
    fn the_series_s_picture_sets_the_scene() {
        let get = |s: &BTreeMap<String, String>, k: &str| s.get(k).cloned();
        let s_menu = |more: &str| parse_menu(&format!("VICTORY_MENU_CONSOLE=series-s\r\n{more}"));
        // not saved yet: the DLSS mode's size, and the mode as it was
        let (s, _) = settings(&options(), &s_menu("VICTORY_MENU_DLSS=balanced\r\n"), Some(Path::new("x")));
        assert_eq!(get(&s, "VICTORY_MENU_S_RES").as_deref(), Some("626"));
        assert_eq!(get(&s, "VICTORY_DLSS_MODE").as_deref(), Some("balanced"));
        // 540 with DLSS: its performance mode, whatever the DLSS line held
        let (s, _) = settings(&options(), &s_menu("VICTORY_MENU_DLSS=quality\r\nVICTORY_MENU_S_RES=540\r\n"), Some(Path::new("x")));
        assert_eq!(get(&s, "VICTORY_DLSS_MODE").as_deref(), Some("performance"));
        assert_eq!(get(&s, "VICTORY_MENU_DLSS").as_deref(), Some("performance"));
        assert_eq!(get(&s, "VICTORY_FSR_PATH"), None);
        // 360 with DLSS: ultra performance
        let (s, _) = settings(&options(), &s_menu("VICTORY_MENU_DLSS=quality
VICTORY_MENU_S_RES=360
"), Some(Path::new("x")));
        assert_eq!(get(&s, "VICTORY_DLSS_MODE").as_deref(), Some("ultraperformance"));
        assert_eq!(get(&s, "VICTORY_MENU_S_RES").as_deref(), Some("360"));
        // DLAA would be 1080, which stops the title at its start: quality, 720
        let (s, _) = settings(&options(), &s_menu("VICTORY_MENU_DLSS=dlaa\r\n"), Some(Path::new("x")));
        assert_eq!((get(&s, "VICTORY_DLSS_MODE").as_deref(), get(&s, "VICTORY_MENU_S_RES").as_deref()), (Some("quality"), Some("720")));
        // without DLSS (off, or no NVIDIA files): the game's 720, never the title's FidelityFX path
        for (more, dir) in [("VICTORY_MENU_DLSS=off\r\nVICTORY_MENU_S_RES=540\r\n", Some(Path::new("x"))), ("VICTORY_MENU_S_RES=540\r\n", None)] {
            let (s, _) = settings(&options(), &s_menu(more), dir);
            assert_eq!((get(&s, "VICTORY_DLSS"), get(&s, "VICTORY_FSR_PATH"), get(&s, "VICTORY_DLSS_MODE")), (None, None, None));
            assert_eq!(get(&s, "VICTORY_MENU_S_RES").as_deref(), Some("720"));
        }
        // 720 without DLSS: the game as it is
        let (s, _) = settings(&options(), &s_menu("VICTORY_MENU_DLSS=off\r\nVICTORY_MENU_S_RES=720\r\n"), None);
        assert_eq!((get(&s, "VICTORY_FSR_PATH"), get(&s, "VICTORY_DLSS_MODE")), (None, None));
        // Series X: the Series S size changes nothing
        let (s, series_s) = settings(&options(), &parse_menu("VICTORY_MENU_S_RES=540\r\n"), Some(Path::new("x")));
        assert!(!series_s);
        assert_eq!((get(&s, "VICTORY_DLSS_MODE").as_deref(), get(&s, "VICTORY_FSR_PATH")), (Some("quality"), None));
    }

    #[test]
    fn keyboard_and_mouse_options_set_their_switches_and_set_still_wins() {
        let mut o = options();
        let (plain, _) = settings(&o, &[], None);
        assert_eq!(plain.get("VICTORY_NATIVE_MOUSE"), None);
        assert_eq!(plain.get("VICTORY_PAD_KEYS"), None);
        o.native_mouse = true;
        o.keys = Some("pc,G=Y".to_owned());
        let (s, _) = settings(&o, &[], None);
        assert_eq!(s.get("VICTORY_NATIVE_MOUSE").map(String::as_str), Some("1"));
        assert_eq!(s.get("VICTORY_PAD_KEYS").map(String::as_str), Some("pc,G=Y"));
        let line = restart_args(&o, Path::new("x.exe"));
        assert!(line.contains("--native-mouse") && line.contains("--keys"), "{line}");
        o.more = vec!["VICTORY_NATIVE_MOUSE=0".to_owned()];
        let (s, _) = settings(&o, &[], None);
        assert_eq!(s.get("VICTORY_NATIVE_MOUSE").map(String::as_str), Some("0"));
    }

    #[test]
    fn options_and_set_are_applied() {
        let mut o = options();
        (o.res, o.dlss, o.framegen, o.fps) = ("1080to1440".to_owned(), "off".to_owned(), Some(4), 30);
        o.more = vec!["VICTORY_AMBIENT=0".to_owned(), "VICTORY_NEW = 2".to_owned()];
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VICTORY_RENDER_1080P"), get("VICTORY_NATIVE_1440P")), (Some("1"), None));
        // no DLSS, so no frame generation either
        assert_eq!((get("VICTORY_DLSS"), get("VICTORY_FRAMEGEN")), (None, None));
        assert_eq!(get("VICTORY_FRAME_INTERVAL_US"), Some("33333"));
        assert_eq!((get("VICTORY_AMBIENT"), get("VICTORY_NEW")), (Some("0"), Some("2")));
    }

    /// AMD's files are offered only to cards without DLSS Frame Generation (or FSR 3 chosen).
    #[test]
    fn cards_with_dlss_frame_generation() {
        use victory_hle::streamline::dlss_framegen_card as fg;
        assert!(fg("NVIDIA GeForce RTX 5070") && fg("NVIDIA GeForce RTX 4070 SUPER") && fg("NVIDIA GeForce RTX 5090 Laptop GPU"));
        assert!(!fg("NVIDIA GeForce RTX 3080 Ti") && !fg("NVIDIA GeForce RTX 2060") && !fg("NVIDIA GeForce GTX 1080"));
        assert!(!fg("AMD Radeon RX 7900 XTX") && !fg("Intel(R) Arc(TM) A770 Graphics") && !fg(""));
        // Workstation cards (#312): Ada and Blackwell have it, Turing and Ampere not.
        assert!(fg("NVIDIA RTX PRO 4000 Blackwell SFF Edition") && fg("NVIDIA RTX 2000 Ada Generation") && fg("NVIDIA RTX 6000 Ada Generation"));
        assert!(!fg("Quadro RTX 5000") && !fg("NVIDIA Quadro RTX 4000") && !fg("NVIDIA RTX A4500") && !fg("NVIDIA RTX A2000 12GB"));
    }

    /// MFG Unlocker is offered only to RTX 20 and 30 cards.
    #[test]
    fn cards_offered_mfg_unlocker() {
        assert!(older_rtx("NVIDIA GeForce RTX 3080 Ti") && older_rtx("NVIDIA GeForce RTX 2060 SUPER") && older_rtx("NVIDIA GeForce RTX 3050 Laptop GPU"));
        assert!(!older_rtx("NVIDIA GeForce RTX 5070") && !older_rtx("NVIDIA GeForce RTX 4090") && !older_rtx("NVIDIA GeForce GTX 1080"));
        assert!(!older_rtx("NVIDIA RTX A2000") && !older_rtx("AMD Radeon RX 7900 XTX") && !older_rtx(""));
    }

    /// Settings read again after `prepare` clears the others survive it.
    #[test]
    fn paths_and_the_named_card_are_kept() {
        for k in ["VICTORY_HOME", "VICTORY_ADAPTER", "VICTORY_CACHE_DIR", "VICTORY_DATA_DIR"] {
            assert!(KEPT.contains(&k), "{k}");
        }
    }

    #[test]
    fn stamps_are_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_795_753_200), "20261127-042000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
    }
}
