use russh::client::{self, Handler};
use russh::keys::ssh_key::{HashAlg, PublicKey};
use russh::keys::PrivateKeyWithHashAlg;
use russh::{Channel, ChannelMsg};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::Emitter;
use tokio::sync::{mpsc, Mutex};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::timeout;

const EXEC_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_EXEC: usize = 5;
pub type ExecRequest = (String, tokio::sync::oneshot::Sender<Result<String, String>>);

use crate::models::connection::{AuthMethod, ConnectionProfile};
use crate::ssh::host_key::HostKeyVerificationManager;

pub(crate) struct ClientHandler {
    pub app_handle: tauri::AppHandle,
    pub host: String,
    pub session_id: String,
    pub host_key_verification: Arc<HostKeyVerificationManager>,
}

impl Handler for ClientHandler {
    type Error = russh::Error;

    #[allow(refining_impl_trait)]
    fn check_server_key(
        &mut self,
        server_public_key: &PublicKey,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<bool, Self::Error>> + Send + '_>> {
        let fingerprint = server_public_key.fingerprint(HashAlg::Sha256).to_string();
        let host = self.host.clone();
        let session_id = self.session_id.clone();
        let verif = self.host_key_verification.clone();
        let app = self.app_handle.clone();

        Box::pin(async move {
            // Already trusted — accept immediately
            if verif.is_known(&host, &fingerprint) {
                let short_fp = if fingerprint.len() > 30 {
                    &fingerprint[..30]
                } else {
                    &fingerprint
                };
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::HostKey",
                        "message": format!("Host key verified from known_hosts: {}", short_fp),
                    }),
                );
                return Ok(true);
            }

            let is_key_changed = verif.get_known_fingerprint(&host).is_some();

            if is_key_changed {
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "warn",
                        "source": "SSH::HostKey",
                        "message": format!("Host key CHANGED for {} — prompting user", host),
                    }),
                );
            }

            // Create pending verification and prompt the user
            let (request_id, rx) = verif
                .create_pending(host.clone(), fingerprint.clone())
                .await;

            let _ = app.emit(
                "host-key-verify",
                serde_json::json!({
                    "requestId": request_id,
                    "host": host,
                    "fingerprint": fingerprint,
                    "sessionId": session_id,
                    "isKeyChanged": is_key_changed,
                }),
            );

            // Wait for user response; treat cancellation as rejection
            match timeout(Duration::from_secs(60), rx).await {
                Ok(Ok(true)) => {
                    let _ = app.emit(
                        "debug-event",
                        serde_json::json!({
                            "session_id": session_id,
                            "level": "info",
                            "source": "SSH::HostKey",
                            "message": "User accepted host key",
                        }),
                    );
                    Ok(true)
                }
                Ok(Ok(false)) | Ok(Err(_)) => {
                    let _ = app.emit(
                        "debug-event",
                        serde_json::json!({
                            "session_id": session_id,
                            "level": "warn",
                            "source": "SSH::HostKey",
                            "message": "User rejected host key",
                        }),
                    );
                    Ok(false)
                }
                Err(_) => {
                    verif.cancel(&request_id).await;
                    let _ = app.emit(
                        "debug-event",
                        serde_json::json!({
                            "session_id": session_id,
                            "level": "warn",
                            "source": "SSH::HostKey",
                            "message": "Host key verification timed out",
                        }),
                    );
                    Ok(false)
                }
            }
        })
    }
}

pub type SharedSession = Arc<russh::client::Handle<ClientHandler>>;

pub struct SshSession {
    pub stdin_tx: mpsc::UnboundedSender<Vec<u8>>,
    pub handle: JoinHandle<()>,
    pub exec_tx: mpsc::Sender<ExecRequest>,
    pub resize_tx: mpsc::UnboundedSender<(u16, u16)>,
    pub session_rx: tokio::sync::oneshot::Receiver<Result<SharedSession, String>>,
}

impl SshSession {
    pub async fn connect(
        profile: ConnectionProfile,
        app_handle: tauri::AppHandle,
        session_id: String,
        host_key_verification: Arc<HostKeyVerificationManager>,
    ) -> Result<(Self, mpsc::Receiver<Vec<u8>>), String> {
        let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let (stdout_tx, stdout_rx) = mpsc::channel::<Vec<u8>>(64);
        let (exec_tx, mut exec_rx) = mpsc::channel::<ExecRequest>(64);
        let (resize_tx, mut resize_rx) = mpsc::unbounded_channel::<(u16, u16)>();

        let (session_tx, session_rx) = tokio::sync::oneshot::channel();

        let app = app_handle.clone();

        let handle = tokio::spawn(async move {
            let t_start = Instant::now();
            let result = async {
                let addr = format!("{}:{}", profile.host, profile.port);
                let config = Arc::new(client::Config {
                    keepalive_interval: profile
                        .keepalive_seconds
                        .filter(|&seconds| seconds > 0)
                        .map(|seconds| Duration::from_secs(seconds.into())),
                    client_id: russh::SshId::Standard(std::borrow::Cow::Borrowed(
                        "SSH-2.0-OpenSSH_9.9",
                    )),
                    ..Default::default()
                });

                // ── DNS ──────────────────────────────────────────
                let t_dns = Instant::now();
                let resolved = timeout(
                    Duration::from_secs(10),
                    tokio::net::lookup_host((profile.host.as_str(), profile.port)),
                )
                .await
                .map_err(|_| "DNS lookup timed out after 10s")?
                .map_err(|e| format!("DNS lookup failed: {}", e))?
                .next()
                .ok_or_else(|| format!("No address found for {}", addr))?;
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::DNS",
                        "message": format!("Resolved {} → {}", addr, resolved),
                        "elapsed_ms": t_dns.elapsed().as_millis(),
                    }),
                );

                // ── TCP connect ──────────────────────────────────
                let t_tcp = Instant::now();
                let stream = match timeout(
                    Duration::from_secs(10),
                    tokio::net::TcpStream::connect(resolved),
                )
                .await
                {
                    Ok(Ok(s)) => s,
                    Ok(Err(e)) => return Err(format!("TCP connect to {} failed: {}", resolved, e)),
                    Err(_) => {
                        return Err(format!("TCP connect to {} timed out after 10s", resolved))
                    }
                };
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::TCP",
                        "message": format!("TCP connected to {}", resolved),
                        "elapsed_ms": t_tcp.elapsed().as_millis(),
                    }),
                );

                // ── SSH handshake ────────────────────────────────
                let t_ssh = Instant::now();
                let handler = ClientHandler {
                    app_handle: app.clone(),
                    host: format!("{}:{}", profile.host, profile.port),
                    session_id: session_id.clone(),
                    host_key_verification: host_key_verification.clone(),
                };
                let mut session = match timeout(
                    Duration::from_secs(75), // includes up to 60s for host key confirmation
                    client::connect_stream(config.clone(), stream, handler),
                )
                .await
                {
                    Ok(Ok(s)) => s,
                    Ok(Err(e)) => return Err(format!("SSH handshake failed: {}", e)),
                    Err(_) => return Err("SSH handshake timed out after 75s".to_string()),
                };
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::Handshake",
                        "message": "SSH handshake complete",
                        "elapsed_ms": t_ssh.elapsed().as_millis(),
                    }),
                );

                // ── Authentication ──────────────────────────────
                let t_auth = Instant::now();
                let auth_method_name: &str;
                let auth = match &profile.auth_method {
                    AuthMethod::Password { password } => {
                        auth_method_name = "password";
                        session
                            .authenticate_password(&profile.username, password)
                            .await
                            .map_err(|e| format!("Password auth failed: {}", e))?
                    }
                    AuthMethod::PrivateKey {
                        private_key_path,
                        passphrase,
                    } => {
                        auth_method_name = "publickey";
                        let key_pair =
                            russh::keys::load_secret_key(private_key_path, passphrase.as_deref())
                                .map_err(|e| format!("Failed to load private key: {}", e))?;

                        let key_with_hash =
                            PrivateKeyWithHashAlg::new(Arc::new(key_pair), Some(HashAlg::Sha512));

                        session
                            .authenticate_publickey(&profile.username, key_with_hash)
                            .await
                            .map_err(|e| format!("Public key auth failed: {}", e))?
                    }
                };
                if !auth.success() {
                    return Err(format!("SSH {auth_method_name} authentication rejected"));
                }
                let _ = app.emit("debug-event", serde_json::json!({
                    "session_id": session_id,
                    "level": "info",
                    "source": "SSH::Auth",
                    "message": format!("Authenticated as {} ({})", profile.username, auth_method_name),
                    "elapsed_ms": t_auth.elapsed().as_millis(),
                }));

                // ── Channel open ────────────────────────────────
                let t_chan = Instant::now();
                let channel: Channel<client::Msg> = session
                    .channel_open_session()
                    .await
                    .map_err(|e| format!("Channel open failed: {}", e))?;
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::Channel",
                        "message": "Channel opened",
                        "elapsed_ms": t_chan.elapsed().as_millis(),
                    }),
                );

                // ── PTY ─────────────────────────────────────────
                let t_pty = Instant::now();
                channel
                    .request_pty(true, "xterm-256color", 80, 24, 0, 0, &[])
                    .await
                    .map_err(|e| format!("PTY request failed: {}", e))?;
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::PTY",
                        "message": "PTY allocated (80x24 xterm-256color)",
                        "elapsed_ms": t_pty.elapsed().as_millis(),
                    }),
                );

                // ── Shell ───────────────────────────────────────
                let t_shell = Instant::now();
                channel
                    .request_shell(true)
                    .await
                    .map_err(|e| format!("Shell start failed: {}", e))?;
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH::Shell",
                        "message": "Shell started",
                        "elapsed_ms": t_shell.elapsed().as_millis(),
                    }),
                );

                let total_ms = t_start.elapsed().as_millis();
                let _ = app.emit(
                    "debug-event",
                    serde_json::json!({
                        "session_id": session_id,
                        "level": "info",
                        "source": "SSH",
                        "message": format!("Session fully established in {}ms", total_ms),
                        "elapsed_ms": total_ms,
                    }),
                );

                Ok::<_, String>((session, channel))
            };

            let result = timeout(Duration::from_secs(125), result)
                .await
                .unwrap_or_else(|_| Err("SSH session setup timed out".into()));
            let (session, channel) = match result {
                Ok(v) => v,
                Err(e) => {
                    let total_ms = t_start.elapsed().as_millis();
                    let _ = app.emit(
                        "debug-event",
                        serde_json::json!({
                            "session_id": session_id,
                            "level": "error",
                            "source": "SSH",
                            "message": format!("Connection failed after {}ms: {}", total_ms, e),
                            "elapsed_ms": total_ms,
                        }),
                    );
                    let _ = app.emit(
                        "connection-status",
                        serde_json::json!({
                            "session_id": session_id,
                            "status": "error",
                            "message": e,
                        }),
                    );
                    let _ = session_tx.send(Err(e));
                    return;
                }
            };

            let _ = app.emit(
                "connection-status",
                serde_json::json!({
                    "session_id": session_id.clone(),
                    "status": "connected",
                }),
            );

            let session = Arc::new(session);
            if session_tx.send(Ok(session.clone())).is_err() {
                return;
            }
            // Dropping this set cancels all child tasks, including on manual abort.
            let mut workers = JoinSet::new();

            // Spawn stdin writer
            let (mut read_half, write_half) = channel.split();
            let write_half = Arc::new(Mutex::new(write_half));

            let wh = write_half.clone();
            workers.spawn(async move {
                while let Some(data) = stdin_rx.recv().await {
                    let writer = wh.lock().await;
                    let cursor = std::io::Cursor::new(data);
                    if writer.data(cursor).await.is_err() {
                        break;
                    }
                }
            });

            // Spawn resize handler
            let wh_resize = write_half.clone();
            workers.spawn(async move {
                while let Some((cols, rows)) = resize_rx.recv().await {
                    let writer = wh_resize.lock().await;
                    if writer
                        .window_change(cols as u32, rows as u32, 0, 0)
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            });

            workers.spawn(async move {
                let mut jobs = JoinSet::new();
                loop {
                    tokio::select! {
                        Some(_) = jobs.join_next(), if !jobs.is_empty() => {}
                        request = exec_rx.recv(), if jobs.len() < MAX_EXEC => {
                            let Some((cmd, mut reply)) = request else { break };
                            if reply.is_closed() { continue; }
                            let sess = session.clone();
                            jobs.spawn(async move {
                                tokio::select! {
                                    _ = reply.closed() => {}
                                    result = timeout(EXEC_TIMEOUT, run_command(sess, cmd)) => {
                                        let _ = reply.send(result.unwrap_or_else(|_| Err("exec timed out".into())));
                                    }
                                }
                            });
                        }
                    }
                }
            });

            // A quiet shell can be healthy indefinitely. russh handles transport keepalives.
            while let Some(message) = read_half.wait().await {
                match message {
                    ChannelMsg::Data { data } => {
                        if stdout_tx.send(data.to_vec()).await.is_err() {
                            break;
                        }
                    }
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }

            let total_life = t_start.elapsed().as_millis();
            let _ = app.emit(
                "debug-event",
                serde_json::json!({
                    "session_id": session_id,
                    "level": "info",
                    "source": "SSH",
                    "message": format!("Session disconnected (lifetime: {}ms)", total_life),
                }),
            );
        });

        Ok((
            Self {
                stdin_tx,
                handle,
                exec_tx,
                resize_tx,
                session_rx,
            },
            stdout_rx,
        ))
    }
}

async fn run_command(sess: SharedSession, cmd: String) -> Result<String, String> {
    let mut exec_channel = {
        sess.channel_open_session()
            .await
            .map_err(|e| format!("exec channel failed: {}", e))?
    };
    exec_channel
        .exec(true, cmd.as_bytes())
        .await
        .map_err(|e| format!("exec failed: {}", e))?;

    let mut output = Vec::new();
    let mut exit_status: Option<u32> = None;
    loop {
        match exec_channel.wait().await {
            Some(ChannelMsg::Data { data }) => {
                output.extend_from_slice(&data);
            }
            Some(ChannelMsg::ExitStatus {
                exit_status: status,
            }) => {
                exit_status = Some(status);
            }
            Some(ChannelMsg::Close) => break,
            None => break,
            _ => {}
        }
    }
    let text = String::from_utf8(output).map_err(|e| format!("utf8: {}", e))?;
    match exit_status {
        Some(0) | None => Ok(text),
        Some(code) => Err(format!("Command exited with code {}", code)),
    }
}
