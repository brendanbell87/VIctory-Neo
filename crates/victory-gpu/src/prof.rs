//! A sampling profiler of the whole process, for finding where the CPU goes:
//! `VICTORY_PROF=<from s>,<seconds>,<file>` (off without it). From `<from s>`
//! after the host is made, for `<seconds>`, every millisecond each thread that
//! ran since the last look (its cycle count moved) is stopped, its stack
//! unwound (up to [`DEPTH`] frames), and let go. At the end the addresses are
//! named with the debug symbols beside the program (DbgHelp) and `<file>`
//! gets, per thread, the functions it was in (self) and under (inclusive).
//!
//! Only threads that ran are counted, so a thread's samples are close to its
//! CPU time in milliseconds.

use std::collections::HashMap;

const DEPTH: usize = 32;

/// Starts the profiler once, if asked for.
pub(crate) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let Ok(asked) = std::env::var("VICTORY_PROF") else { return };
        let mut parts = asked.splitn(3, ',');
        let (Some(from), Some(secs), Some(file)) = (parts.next(), parts.next(), parts.next()) else {
            tracing::warn!(asked, "VICTORY_PROF: <from s>,<seconds>,<file>");
            return;
        };
        let (Ok(from), Ok(secs)) = (from.trim().parse::<f64>(), secs.trim().parse::<f64>()) else {
            tracing::warn!(asked, "VICTORY_PROF: <from s>,<seconds>,<file>");
            return;
        };
        let file = std::path::PathBuf::from(file.trim());
        let _ = std::thread::Builder::new().name("victory-prof".into()).spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs_f64(from));
            tracing::info!(secs, file = %file.display(), "profiling the process (VICTORY_PROF)");
            let (stacks, names) = run(secs);
            match write(&file, &stacks, &names) {
                Ok(()) => tracing::info!(file = %file.display(), "profile written (VICTORY_PROF)"),
                Err(e) => tracing::warn!(error = %e, "profile not written (VICTORY_PROF)"),
            }
        });
    });
}

/// (thread, stack leaf first) -> samples.
type Stacks = HashMap<(u32, Vec<u64>), u64>;
// (Weights are thousands of cycles: about 3.7 a microsecond on a 5900X; per thread, they add to its CPU time.)

fn thread_ids() -> Vec<u32> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    let mut ids = Vec::new();
    // SAFETY: a snapshot of threads, walked with an entry of the size it says.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snap == INVALID_HANDLE_VALUE {
            return ids;
        }
        let me = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = size_of::<THREADENTRY32>() as u32;
        let mut ok = Thread32First(snap, &mut entry);
        while ok != 0 {
            if entry.th32OwnerProcessID == me {
                ids.push(entry.th32ThreadID);
            }
            ok = Thread32Next(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    ids
}

fn thread_name(handle: *mut std::ffi::c_void) -> String {
    use windows_sys::Win32::System::Threading::GetThreadDescription;
    let mut text: *mut u16 = std::ptr::null_mut();
    // SAFETY: the thread's own description, a string the system allocated (not freed: a few, once).
    unsafe {
        if GetThreadDescription(handle, &mut text) < 0 || text.is_null() {
            return String::new();
        }
        let mut n = 0;
        while *text.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(text, n))
    }
}

fn run(secs: f64) -> (Stacks, HashMap<u32, String>) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        CONTEXT, CONTEXT_FULL_AMD64, GetThreadContext, RtlLookupFunctionEntry, RtlVirtualUnwind, UNW_FLAG_NHANDLER,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentThreadId, OpenThread, ResumeThread, SuspendThread, THREAD_GET_CONTEXT,
        THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
    };
    use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
    #[repr(C, align(16))]
    struct Aligned(CONTEXT);
    struct Seen {
        handle: *mut std::ffi::c_void,
        cycles: u64,
    }
    let me = unsafe { GetCurrentThreadId() };
    let mut threads: HashMap<u32, Seen> = HashMap::new();
    let mut names: HashMap<u32, String> = HashMap::new();
    let mut stacks: Stacks = HashMap::new();
    let started = std::time::Instant::now();
    let mut listed = started - std::time::Duration::from_secs(10);
    let mut frames = [0u64; DEPTH];
    while started.elapsed().as_secs_f64() < secs {
        if listed.elapsed().as_millis() >= 500 {
            listed = std::time::Instant::now();
            for id in thread_ids() {
                if id == me || threads.contains_key(&id) {
                    continue;
                }
                // SAFETY: a thread of this process.
                let handle = unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id) };
                if handle.is_null() {
                    continue;
                }
                names.insert(id, thread_name(handle));
                threads.insert(id, Seen { handle, cycles: 0 });
            }
        }
        for (&id, seen) in threads.iter_mut() {
            let mut cycles = 0u64;
            // SAFETY: an open handle.
            if unsafe { QueryThreadCycleTime(seen.handle, &mut cycles) } == 0 || cycles == seen.cycles {
                continue;
            }
            let ran = seen.cycles != 0;
            // The weight of this sample: the thousands of cycles the thread ran since the last look.
            let weight = ((cycles - seen.cycles) / 1000).max(1);
            seen.cycles = cycles;
            if !ran {
                continue;
            }
            let mut n = 0;
            // SAFETY: the thread is stopped while its context is read and its
            // stack unwound (reads of its stack and of the images' unwind
            // tables, nothing allocated), then let go.
            unsafe {
                if SuspendThread(seen.handle) == u32::MAX {
                    continue;
                }
                let mut context = Aligned(std::mem::zeroed());
                context.0.ContextFlags = CONTEXT_FULL_AMD64;
                if GetThreadContext(seen.handle, &mut context.0) != 0 {
                    let c = &mut context.0;
                    while n < DEPTH && c.Rip != 0 {
                        frames[n] = c.Rip;
                        n += 1;
                        let mut base = 0u64;
                        let entry = RtlLookupFunctionEntry(c.Rip, &mut base, std::ptr::null_mut());
                        if entry.is_null() {
                            // A leaf: the return address is on top of the stack.
                            if c.Rsp == 0 || c.Rsp & 7 != 0 {
                                break;
                            }
                            c.Rip = (c.Rsp as *const u64).read_volatile();
                            c.Rsp += 8;
                        } else {
                            let mut data = std::ptr::null_mut();
                            let mut frame = 0u64;
                            RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, c.Rip, entry, c, &mut data, &mut frame, std::ptr::null_mut());
                        }
                        if c.Rip < 0x10000 {
                            break;
                        }
                    }
                }
                ResumeThread(seen.handle);
            }
            if n > 0 {
                *stacks.entry((id, frames[..n].to_vec())).or_default() += weight;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    for seen in threads.values() {
        // SAFETY: opened above.
        unsafe { CloseHandle(seen.handle) };
    }
    (stacks, names)
}

/// Names `addresses` with DbgHelp: `function` or `module+rva`.
fn symbols(addresses: impl Iterator<Item = u64>) -> HashMap<u64, String> {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SYMBOL_INFOW, SYMOPT_DEFERRED_LOADS, SYMOPT_UNDNAME, SymFromAddrW, SymInitializeW, SymSetOptions,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut named = HashMap::new();
    // SAFETY: DbgHelp on this process, from this thread alone; a symbol buffer
    // with room for the name it is told of.
    unsafe {
        SymSetOptions(SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS);
        let process = GetCurrentProcess();
        let ok = SymInitializeW(process, std::ptr::null(), 1) != 0;
        #[repr(C, align(8))]
        struct Buf([u8; size_of::<SYMBOL_INFOW>() + 1024 * 2]);
        let mut buf = Buf([0; size_of::<SYMBOL_INFOW>() + 1024 * 2]);
        for a in addresses {
            if named.contains_key(&a) {
                continue;
            }
            let info = buf.0.as_mut_ptr().cast::<SYMBOL_INFOW>();
            std::ptr::write_bytes(buf.0.as_mut_ptr(), 0, buf.0.len());
            (*info).SizeOfStruct = size_of::<SYMBOL_INFOW>() as u32;
            (*info).MaxNameLen = 1024;
            let mut offset = 0u64;
            let name = if ok && SymFromAddrW(process, a, &mut offset, info) != 0 {
                let len = ((*info).NameLen as usize).min(1024);
                String::from_utf16_lossy(std::slice::from_raw_parts((*info).Name.as_ptr(), len))
            } else {
                module_rva(a)
            };
            named.insert(a, name);
        }
    }
    named
}

fn module_rva(a: u64) -> String {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
    };
    let mut module = std::ptr::null_mut();
    // SAFETY: a lookup of the module an address is in.
    unsafe {
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            a as *const u16,
            &mut module,
        ) == 0
        {
            return format!("?{a:#x}");
        }
        let mut path = [0u16; 260];
        let n = GetModuleFileNameW(module, path.as_mut_ptr(), 260) as usize;
        let path = String::from_utf16_lossy(&path[..n]);
        let file = path.rsplit(['\\', '/']).next().unwrap_or("").to_owned();
        format!("{file}+{:#x}", a - module as u64)
    }
}

fn write(file: &std::path::Path, stacks: &Stacks, names: &HashMap<u32, String>) -> std::io::Result<()> {
    use std::io::Write;
    let named = symbols(stacks.keys().flat_map(|(_, s)| s.iter().copied()));
    let name = |a: &u64| named.get(a).cloned().unwrap_or_default();
    let mut per_thread: HashMap<u32, (u64, HashMap<String, u64>, HashMap<String, u64>, HashMap<String, u64>)> = HashMap::new();
    for ((id, stack), &n) in stacks {
        let t = per_thread.entry(*id).or_default();
        t.0 += n;
        *t.1.entry(name(&stack[0])).or_default() += n;
        let mut seen: Vec<String> = Vec::new();
        for a in stack {
            let f = name(a);
            if !seen.contains(&f) {
                *t.2.entry(f.clone()).or_default() += n;
                seen.push(f);
            }
        }
        // The leaf with its first two callers, to tell a lock's or a copy's callers apart; past the
        // system's frames (a wait's, a lock's) to the first five of ours, where it waits.
        let ours = stack.iter().map(&name).skip_while(|f| !f.contains("::")).take(5).collect::<Vec<_>>();
        let chain = if ours.is_empty() || name(&stack[0]).contains("::") {
            stack.iter().take(3).map(&name).collect::<Vec<_>>().join(" < ")
        } else {
            format!("{} << {}", name(&stack[0]), ours.join(" < "))
        };
        *t.3.entry(chain).or_default() += n;
    }
    let mut threads: Vec<_> = per_thread.into_iter().collect();
    threads.sort_by_key(|t| std::cmp::Reverse(t.1.0));
    let mut out = std::fs::File::create(file)?;
    for (id, (total, own, under, chains)) in threads {
        if total < 3700 * 20 {
            continue;
        }
        writeln!(out, "=== thread {id} \"{}\": {:.0} ms of CPU", names.get(&id).map_or("", String::as_str), total as f64 / 3700.0)?;
        let top = |m: &HashMap<String, u64>, k: usize| {
            let mut v: Vec<_> = m.iter().collect();
            v.sort_by_key(|e| std::cmp::Reverse(*e.1));
            v.into_iter().take(k).map(|(f, n)| (f.clone(), *n)).collect::<Vec<_>>()
        };
        writeln!(out, "-- self")?;
        for (f, n) in top(&own, 40) {
            writeln!(out, "{:6} {:5.1}%  {f}", n, 100.0 * n as f64 / total as f64)?;
        }
        writeln!(out, "-- inclusive")?;
        for (f, n) in top(&under, 60) {
            writeln!(out, "{:6} {:5.1}%  {f}", n, 100.0 * n as f64 / total as f64)?;
        }
        writeln!(out, "-- leaf < caller < caller")?;
        for (f, n) in top(&chains, 30) {
            writeln!(out, "{:6} {:5.1}%  {f}", n, 100.0 * n as f64 / total as f64)?;
        }
        writeln!(out)?;
    }
    Ok(())
}
