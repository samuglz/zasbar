//! Ejecutar un programa de una extensión: sin consola, con plazo y con tope de salida.

use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::{
    JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE},
    Threading::GetCurrentProcess,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_OUTPUT: usize = 5 * 1024 * 1024;

#[derive(Debug)]
pub struct Output {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug, PartialEq)]
pub enum RunError {
    Start,
    Timeout,
    TooBig,
}

/// Los argumentos van tal cual, sin intérprete; `env` se suma al entorno.
pub fn run(exe: &Path, args: &[String], env: &[(String, String)], input: &[u8], limit: Duration) -> Result<Output, RunError> {
    let deadline = Instant::now() + limit;
    let mut child = Command::new(exe)
        .args(args)
        .envs(env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| RunError::Start)?;
    // Entrada y salidas van aparte: un programa que no lee o no para de escribir no bloquea.
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_vec();
        thread::spawn(move || stdin.write_all(&input));
    }
    let (sender, received) = mpsc::channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [child.stdout.take().map(|p| Box::new(p) as _), child.stderr.take().map(|p| Box::new(p) as _)];
    for (n, pipe) in pipes.into_iter().flatten().enumerate() {
        let sender = sender.clone();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.take(MAX_OUTPUT as u64 + 1).read_to_end(&mut bytes);
            sender.send((n, bytes))
        });
    }
    let mut outputs = [String::new(), String::new()];
    let mut total = 0;
    for _ in 0..2 {
        let Ok((n, bytes)) = received.recv_timeout(deadline.saturating_duration_since(Instant::now())) else {
            return Err(stop(child, RunError::Timeout));
        };
        total += bytes.len();
        if total > MAX_OUTPUT {
            return Err(stop(child, RunError::TooBig));
        }
        outputs[n] = String::from_utf8_lossy(&bytes).into_owned();
    }
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let [stdout, stderr] = outputs;
                return Ok(Output { code: status.code().unwrap_or(-1), stdout, stderr });
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            _ => return Err(stop(child, RunError::Timeout)),
        }
    }
}

fn stop(mut child: Child, why: RunError) -> RunError {
    let _ = child.kill();
    let _ = child.wait();
    why
}

/// Al terminar este proceso, como sea, mueren los que haya lanzado.
pub fn kill_children_on_exit() -> bool {
    unsafe {
        let Ok(job) = CreateJobObjectW(None, None) else { return false };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let size = std::mem::size_of_val(&limits) as u32;
        // El identificador no se cierra: lo cierra Windows al acabar el proceso, y ahí mata.
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size).is_ok()
            && AssignProcessToJobObject(job, GetCurrentProcess()).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(line: &str, input: &[u8], limit: u64) -> Result<Output, RunError> {
        let exe = crate::platform::shell::system(r"System32\cmd.exe");
        let args: Vec<String> = ["/d", "/c", line].map(String::from).into();
        run(Path::new(&exe), &args, &[("ZASBAR_TEST".into(), "hola".into())], input, Duration::from_millis(limit))
    }

    #[test]
    fn salida_entorno_y_topes() {
        let out = cmd("echo %ZASBAR_TEST%& echo mal 1>&2& exit 3", b"", 5000).unwrap();
        assert_eq!((out.code, out.stdout.trim(), out.stderr.trim()), (3, "hola", "mal"));
        let started = Instant::now();
        assert_eq!(cmd("ping -n 30 127.0.0.1", b"", 1000).unwrap_err(), RunError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(3));
        // Una entrada grande a quien no la lee no bloquea.
        assert_eq!(cmd("exit 0", &vec![b'a'; 1024 * 1024], 5000).unwrap().code, 0);
        assert_eq!(cmd("for /l %i in (0,0,1) do @echo 0123456789012345678901234567890123456789012345678901234567890123456789", b"", 20000).unwrap_err(), RunError::TooBig);
        assert_eq!(run(Path::new(r"C:\no\existe.exe"), &[], &[], b"", Duration::from_secs(1)).unwrap_err(), RunError::Start);
    }
}
