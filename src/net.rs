use bevy::prelude::*;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const UDP_DISCOVERY_PORT: u16 = 45678;
pub const TCP_GAME_PORT: u16 = 45679;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetMode {
    LocalHotseat,
    HostWhite,
    ClientBlack,
}

#[derive(Clone, Debug)]
pub struct DiscoveredHost {
    pub name: String,
    pub ip: String,
    pub last_seen: Instant,
}

pub enum NetCommand {
    SendMoveUci(String),
    SendReset,
}

pub enum NetEvent {
    ClientConnected(String),
    RemoteMoveUci(String),
    RemoteReset,
    Disconnected(String),
}

#[derive(Resource)]
pub struct LanNetworkState {
    pub mode: NetMode,
    pub connected: bool,
    pub status_banner: String,
    pub discovered_hosts: Arc<Mutex<Vec<DiscoveredHost>>>,
    pub cmd_tx: Option<Sender<NetCommand>>,
    pub evt_rx: Option<Arc<Mutex<Receiver<NetEvent>>>>,
    pub host_active_flag: Arc<Mutex<bool>>,
}

impl Default for LanNetworkState {
    fn default() -> Self {
        let discovered_hosts = Arc::new(Mutex::new(Vec::new()));
        spawn_udp_listener(Arc::clone(&discovered_hosts));

        Self {
            mode: NetMode::LocalHotseat,
            connected: false,
            status_banner: "Режим: Локальная игра на одном ПК".to_string(),
            discovered_hosts,
            cmd_tx: None,
            evt_rx: None,
            host_active_flag: Arc::new(Mutex::new(false)),
        }
    }
}

impl LanNetworkState {
    pub fn stop_network(&mut self) {
        if let Ok(mut f) = self.host_active_flag.lock() {
            *f = false;
        }
        self.cmd_tx = None;
        self.evt_rx = None;
        self.connected = false;
    }

    pub fn start_hosting(&mut self) {
        self.stop_network();
        self.mode = NetMode::HostWhite;
        self.status_banner = "Ожидание соперника в локальной сети (Вы: Белые / Ртуть)...".to_string();

        let (cmd_tx, cmd_rx) = channel::<NetCommand>();
        let (evt_tx, evt_rx) = channel::<NetEvent>();
        self.cmd_tx = Some(cmd_tx);
        self.evt_rx = Some(Arc::new(Mutex::new(evt_rx)));

        let active_flag = Arc::new(Mutex::new(true));
        self.host_active_flag = Arc::clone(&active_flag);

        // Поток UDP Broadcast маячка, чтобы второй игрок сразу увидел сервер в списке
        let beacon_flag = Arc::clone(&active_flag);
        thread::spawn(move || {
            let host_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "MercuryHost".to_string());
            if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
                let _ = sock.set_broadcast(true);
                let payload = format!("MERCURY_CHESS_HOST|{}|{}", host_name, TCP_GAME_PORT);
                while beacon_flag.lock().map(|g| *g).unwrap_or(false) {
                    let _ = sock.send_to(
                        payload.as_bytes(),
                        format!("255.255.255.255:{}", UDP_DISCOVERY_PORT),
                    );
                    thread::sleep(Duration::from_secs(1));
                }
            }
        });

        // Поток TCP-сервера партии
        thread::spawn(move || {
            let listener = match TcpListener::bind(format!("0.0.0.0:{}", TCP_GAME_PORT)) {
                Ok(l) => l,
                Err(e) => {
                    let _ = evt_tx.send(NetEvent::Disconnected(format!("Ошибка порта: {}", e)));
                    return;
                }
            };
            let _ = listener.set_nonblocking(true);

            while active_flag.lock().map(|g| *g).unwrap_or(false) {
                if let Ok((stream, addr)) = listener.accept() {
                    if let Ok(mut f) = active_flag.lock() {
                        *f = false; // Останавливаем рассылку маячка после подключения игрока
                    }
                    let _ = evt_tx.send(NetEvent::ClientConnected(addr.ip().to_string()));
                    run_tcp_session(stream, cmd_rx, evt_tx);
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
    }

    pub fn connect_to_ip(&mut self, ip: &str) {
        self.stop_network();
        self.mode = NetMode::ClientBlack;
        self.status_banner = format!("Подключение к {}...", ip);

        let (cmd_tx, cmd_rx) = channel::<NetCommand>();
        let (evt_tx, evt_rx) = channel::<NetEvent>();
        self.cmd_tx = Some(cmd_tx);
        self.evt_rx = Some(Arc::new(Mutex::new(evt_rx)));

        let target = format!("{}:{}", ip, TCP_GAME_PORT);
        thread::spawn(move || match TcpStream::connect(&target) {
            Ok(stream) => {
                let _ = evt_tx.send(NetEvent::ClientConnected(target));
                run_tcp_session(stream, cmd_rx, evt_tx);
            }
            Err(e) => {
                let _ = evt_tx.send(NetEvent::Disconnected(format!("Не удалось подключиться: {}", e)));
            }
        });
    }
}

fn spawn_udp_listener(hosts: Arc<Mutex<Vec<DiscoveredHost>>>) {
    thread::spawn(move || {
        let Ok(sock) = UdpSocket::bind(format!("0.0.0.0:{}", UDP_DISCOVERY_PORT)) else {
            return;
        };
        let _ = sock.set_read_timeout(Some(Duration::from_millis(500)));
        let mut buf = [0u8; 256];

        loop {
            if let Ok((len, addr)) = sock.recv_from(&mut buf) {
                if let Ok(msg) = std::str::from_utf8(&buf[..len]) {
                    let parts: Vec<&str> = msg.split('|').collect();
                    if parts.len() >= 2 && parts[0] == "MERCURY_CHESS_HOST" {
                        let name = parts[1].to_string();
                        let ip = addr.ip().to_string();
                        if let Ok(mut list) = hosts.lock() {
                            if let Some(existing) = list.iter_mut().find(|h| h.ip == ip) {
                                existing.name = name;
                                existing.last_seen = Instant::now();
                            } else {
                                list.push(DiscoveredHost {
                                    name,
                                    ip,
                                    last_seen: Instant::now(),
                                });
                            }
                        }
                    }
                }
            }

            if let Ok(mut list) = hosts.lock() {
                list.retain(|h| h.last_seen.elapsed() < Duration::from_secs(4));
            }
        }
    });
}

fn run_tcp_session(
    mut stream: TcpStream,
    cmd_rx: Receiver<NetCommand>,
    evt_tx: Sender<NetEvent>,
) {
    let Ok(read_stream) = stream.try_clone() else {
        return;
    };

    // Поток чтения входящих ходов от соперника
    let evt_tx_read = evt_tx.clone();
    thread::spawn(move || {
        let mut reader = BufReader::new(read_stream);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = evt_tx_read.send(NetEvent::Disconnected("Соперник отключился".to_string()));
                    break;
                }
                Ok(_) => {
                    let trimmed = line.trim();
                    if let Some(uci) = trimmed.strip_prefix("MOVE:") {
                        let _ = evt_tx_read.send(NetEvent::RemoteMoveUci(uci.to_string()));
                    } else if trimmed == "RESET" {
                        let _ = evt_tx_read.send(NetEvent::RemoteReset);
                    }
                }
            }
        }
    });

    // Цикл отправки наших ходов сопернику
    while let Ok(cmd) = cmd_rx.recv() {
        let msg = match cmd {
            NetCommand::SendMoveUci(uci) => format!("MOVE:{}\n", uci),
            NetCommand::SendReset => "RESET\n".to_string(),
        };
        if stream.write_all(msg.as_bytes()).is_err() {
            let _ = evt_tx.send(NetEvent::Disconnected("Потеряно соединение".to_string()));
            break;
        }
    }
}
