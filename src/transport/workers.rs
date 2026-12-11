use socket2::{Domain, Protocol, Socket, Type};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::mpsc::Sender as StdSender;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{broadcast, mpsc, watch};

use crate::protocols::iec61162_450;
use crate::transport::config::{PortConfig, PortKind, WireCodec, WorkerEvent};

/// Event-driven asynchronous workers running on a single lightweight Tokio current-thread runtime.
/// Eliminates per-port OS threads and 20ms busy-sleep loops for low-CPU operation on Raspberry Pi Zero.
pub(crate) struct PortWorker;

impl PortWorker {
    pub(crate) async fn run(
        cfg: PortConfig,
        stop_rx: watch::Receiver<bool>,
        tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        match cfg.kind {
            PortKind::UdpUnicast | PortKind::UdpBroadcast => {
                Self::run_udp(cfg, stop_rx, tx_rx, ev_tx).await;
            }
            PortKind::UdpMulticast => {
                Self::run_multicast(cfg, stop_rx, tx_rx, ev_tx).await;
            }
            PortKind::TcpClient => {
                Self::run_tcp_client(cfg, stop_rx, tx_rx, ev_tx).await;
            }
            PortKind::TcpServer => {
                Self::run_tcp_server(cfg, stop_rx, tx_rx, ev_tx).await;
            }
            PortKind::Serial => {
                let _ = tokio::task::spawn_blocking(move || {
                    Self::run_serial_blocking(cfg, stop_rx, tx_rx, ev_tx);
                })
                .await;
            }
        }
    }

    fn emit_status(ev_tx: &StdSender<WorkerEvent>, port_id: &str, is_open: bool, message: String) {
        let _ = ev_tx.send(WorkerEvent::Status {
            port_id: port_id.to_string(),
            is_open,
            message,
        });
    }

    async fn run_udp(
        cfg: PortConfig,
        mut stop_rx: watch::Receiver<bool>,
        mut tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        let bind_addr = if cfg.direction.can_rx() {
            format!("{}:{}", cfg.local_bind_host, cfg.local_bind_port)
        } else {
            "0.0.0.0:0".to_string()
        };

        let sock = match UdpSocket::bind(&bind_addr).await {
            Ok(s) => s,
            Err(_) => match UdpSocket::bind("0.0.0.0:0").await {
                Ok(s) => s,
                Err(e) => {
                    Self::emit_status(&ev_tx, &cfg.id, false, format!("UDP bind error: {}", e));
                    return;
                }
            },
        };

        if cfg.kind == PortKind::UdpBroadcast {
            let _ = sock.set_broadcast(true);
        }

        let target_addr = format!("{}:{}", cfg.remote_host, cfg.remote_port);
        let suffix = if cfg.uses_iec_61162_450() {
            " [IEC 61162-450]"
        } else {
            ""
        };
        Self::emit_status(&ev_tx, &cfg.id, true, format!("Active ({}){}", target_addr, suffix));

        let mut rx_buf = [0u8; 4096];
        loop {
            if *stop_rx.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                maybe_msg = tx_rx.recv() => {
                    let Some(msg) = maybe_msg else { break; };
                    if cfg.direction.can_tx() {
                        if let Ok(sent) = sock.send_to(&msg, &target_addr).await {
                            let _ = ev_tx.send(WorkerEvent::TxSent {
                                port_id: cfg.id.clone(),
                                bytes: sent,
                            });
                        }
                    }
                }
                res = sock.recv_from(&mut rx_buf), if cfg.direction.can_rx() => {
                    if let Ok((n, _src)) = res {
                        for line in iec61162_450::extract_udp_datagram_lines(&rx_buf[..n]) {
                            let _ = ev_tx.send(WorkerEvent::RxLine {
                                port_id: cfg.id.clone(),
                                port_name: cfg.name.clone(),
                                line,
                            });
                        }
                    }
                }
            }
        }
    }

    fn build_multicast_std_socket(cfg: &PortConfig) -> Result<(std::net::UdpSocket, SocketAddr), String> {
        let mcast_ip: Ipv4Addr = cfg
            .multicast_group
            .parse()
            .map_err(|e| format!("Invalid multicast IP: {}", e))?;
        let iface_ip: Ipv4Addr = cfg
            .multicast_interface
            .parse()
            .unwrap_or(Ipv4Addr::UNSPECIFIED);

        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))
            .map_err(|e| format!("Socket error: {}", e))?;
        let _ = socket.set_reuse_address(true);
        #[cfg(unix)]
        let _ = socket.set_reuse_port(true);

        let bind_port = if cfg.direction.can_rx() {
            cfg.multicast_port
        } else {
            0
        };
        let bind_sockaddr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, bind_port));
        socket
            .bind(&bind_sockaddr.into())
            .map_err(|e| format!("Multicast bind error: {}", e))?;

        let _ = socket.set_multicast_ttl_v4(cfg.multicast_ttl);
        let _ = socket.set_multicast_loop_v4(cfg.multicast_loopback);
        let _ = socket.set_multicast_if_v4(&iface_ip);
        if cfg.direction.can_rx() {
            let _ = socket.join_multicast_v4(&mcast_ip, &iface_ip);
        }

        let std_sock: std::net::UdpSocket = socket.into();
        std_sock
            .set_nonblocking(true)
            .map_err(|e| format!("Nonblocking error: {}", e))?;
        let dest_addr = SocketAddr::from((mcast_ip, cfg.multicast_port));
        Ok((std_sock, dest_addr))
    }

    async fn run_multicast(
        cfg: PortConfig,
        mut stop_rx: watch::Receiver<bool>,
        mut tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        let (std_sock, dest_addr) = match Self::build_multicast_std_socket(&cfg) {
            Ok(pair) => pair,
            Err(msg) => {
                Self::emit_status(&ev_tx, &cfg.id, false, msg);
                return;
            }
        };

        let udp_sock = match UdpSocket::from_std(std_sock) {
            Ok(s) => s,
            Err(e) => {
                Self::emit_status(&ev_tx, &cfg.id, false, format!("Async socket error: {}", e));
                return;
            }
        };

        let suffix = if cfg.uses_iec_61162_450() {
            " [IEC 61162-450]"
        } else {
            ""
        };
        Self::emit_status(
            &ev_tx,
            &cfg.id,
            true,
            format!("Multicast Active ({}){}", dest_addr, suffix),
        );

        let mut rx_buf = [0u8; 4096];
        loop {
            if *stop_rx.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                maybe_msg = tx_rx.recv() => {
                    let Some(msg) = maybe_msg else { break; };
                    if cfg.direction.can_tx() {
                        if let Ok(sent) = udp_sock.send_to(&msg, dest_addr).await {
                            let _ = ev_tx.send(WorkerEvent::TxSent {
                                port_id: cfg.id.clone(),
                                bytes: sent,
                            });
                        }
                    }
                }
                res = udp_sock.recv_from(&mut rx_buf), if cfg.direction.can_rx() => {
                    if let Ok((n, _)) = res {
                        for line in iec61162_450::extract_udp_datagram_lines(&rx_buf[..n]) {
                            let _ = ev_tx.send(WorkerEvent::RxLine {
                                port_id: cfg.id.clone(),
                                port_name: cfg.name.clone(),
                                line,
                            });
                        }
                    }
                }
            }
        }
    }

    async fn run_tcp_client(
        cfg: PortConfig,
        mut stop_rx: watch::Receiver<bool>,
        mut tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        let addr = format!("{}:{}", cfg.remote_host, cfg.remote_port);
        let stream = match TcpStream::connect(&addr).await {
            Ok(s) => s,
            Err(e) => {
                Self::emit_status(&ev_tx, &cfg.id, false, format!("TCP connect failed: {}", e));
                return;
            }
        };
        let _ = stream.set_nodelay(true);
        Self::emit_status(&ev_tx, &cfg.id, true, format!("Connected to {}", addr));

        let (read_half, mut write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);
        let mut rx_line = String::new();

        loop {
            if *stop_rx.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                maybe_msg = tx_rx.recv() => {
                    let Some(msg) = maybe_msg else { break; };
                    if cfg.direction.can_tx() {
                        if write_half.write_all(&msg).await.is_ok() {
                            let _ = ev_tx.send(WorkerEvent::TxSent {
                                port_id: cfg.id.clone(),
                                bytes: msg.len(),
                            });
                        } else {
                            Self::emit_status(&ev_tx, &cfg.id, false, "TCP write closed".to_string());
                            break;
                        }
                    }
                }
                res = reader.read_line(&mut rx_line), if cfg.direction.can_rx() => {
                    match res {
                        Ok(0) => {
                            Self::emit_status(&ev_tx, &cfg.id, false, "TCP peer disconnected".to_string());
                            break;
                        }
                        Ok(_) => {
                            let trimmed = rx_line.trim().to_string();
                            rx_line.clear();
                            if !trimmed.is_empty() {
                                let _ = ev_tx.send(WorkerEvent::RxLine {
                                    port_id: cfg.id.clone(),
                                    port_name: cfg.name.clone(),
                                    line: trimmed,
                                });
                            }
                        }
                        Err(_) => break,
                    }
                }
            }
        }
    }

    async fn run_tcp_server(
        cfg: PortConfig,
        mut stop_rx: watch::Receiver<bool>,
        mut tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        let bind_addr = format!("{}:{}", cfg.local_bind_host, cfg.local_bind_port);
        let listener = match TcpListener::bind(&bind_addr).await {
            Ok(l) => l,
            Err(e) => {
                Self::emit_status(&ev_tx, &cfg.id, false, format!("TCP bind failed: {}", e));
                return;
            }
        };

        Self::emit_status(
            &ev_tx,
            &cfg.id,
            true,
            format!("Listening on {} (0 clients)", bind_addr),
        );

        let (bcast_tx, _) = broadcast::channel::<Vec<u8>>(256);

        loop {
            if *stop_rx.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                accepted = listener.accept() => {
                    if let Ok((client, _addr)) = accepted {
                        let _ = client.set_nodelay(true);
                        let client_bcast_rx = bcast_tx.subscribe();
                        let client_stop = stop_rx.clone();
                        let client_ev = ev_tx.clone();
                        let port_id = cfg.id.clone();
                        let port_name = cfg.name.clone();
                        let can_rx = cfg.direction.can_rx();
                        let can_tx = cfg.direction.can_tx();

                        tokio::spawn(Self::handle_tcp_client(
                            client,
                            client_bcast_rx,
                            client_stop,
                            client_ev,
                            port_id,
                            port_name,
                            can_rx,
                            can_tx,
                        ));

                        let count = bcast_tx.receiver_count();
                        Self::emit_status(
                            &ev_tx,
                            &cfg.id,
                            true,
                            format!("Listening on {} ({} clients)", bind_addr, count),
                        );
                    }
                }
                maybe_msg = tx_rx.recv() => {
                    let Some(msg) = maybe_msg else { break; };
                    if cfg.direction.can_tx() && bcast_tx.receiver_count() > 0 {
                        let len = msg.len();
                        if bcast_tx.send(msg).is_ok() {
                            let _ = ev_tx.send(WorkerEvent::TxSent {
                                port_id: cfg.id.clone(),
                                bytes: len,
                            });
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn handle_tcp_client(
        stream: TcpStream,
        mut bcast_rx: broadcast::Receiver<Vec<u8>>,
        mut stop_rx: watch::Receiver<bool>,
        ev_tx: StdSender<WorkerEvent>,
        port_id: String,
        port_name: String,
        can_rx: bool,
        can_tx: bool,
    ) {
        let (read_half, mut write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);
        let mut line = String::new();

        loop {
            if *stop_rx.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                msg = bcast_rx.recv(), if can_tx => {
                    match msg {
                        Ok(bytes) => {
                            if write_half.write_all(&bytes).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                res = reader.read_line(&mut line), if can_rx => {
                    match res {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let trimmed = line.trim().to_string();
                            line.clear();
                            if !trimmed.is_empty() {
                                let _ = ev_tx.send(WorkerEvent::RxLine {
                                    port_id: port_id.clone(),
                                    port_name: port_name.clone(),
                                    line: trimmed,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    fn run_serial_blocking(
        cfg: PortConfig,
        stop_rx: watch::Receiver<bool>,
        mut tx_rx: mpsc::UnboundedReceiver<Vec<u8>>,
        ev_tx: StdSender<WorkerEvent>,
    ) {
        let builder = serialport::new(&cfg.serial_port_name, cfg.baud_rate)
            .data_bits(if cfg.data_bits == 7 {
                serialport::DataBits::Seven
            } else {
                serialport::DataBits::Eight
            })
            .parity(if cfg.parity_none {
                serialport::Parity::None
            } else {
                serialport::Parity::Even
            })
            .stop_bits(if cfg.stop_bits == 2 {
                serialport::StopBits::Two
            } else {
                serialport::StopBits::One
            })
            .timeout(Duration::from_millis(50));

        let mut port = match builder.open() {
            Ok(p) => p,
            Err(e) => {
                Self::emit_status(&ev_tx, &cfg.id, false, format!("Serial error: {}", e));
                return;
            }
        };

        Self::emit_status(
            &ev_tx,
            &cfg.id,
            true,
            format!("Opened {} @ {}", cfg.serial_port_name, cfg.baud_rate),
        );

        let mut rx_accum = String::new();
        let mut buf = [0u8; 512];

        while !*stop_rx.borrow() {
            while let Ok(msg) = tx_rx.try_recv() {
                if cfg.direction.can_tx() && port.write_all(&msg).is_ok() {
                    let _ = ev_tx.send(WorkerEvent::TxSent {
                        port_id: cfg.id.clone(),
                        bytes: msg.len(),
                    });
                }
            }

            if cfg.direction.can_rx() {
                if let Ok(n) = port.read(&mut buf) {
                    if n > 0 {
                        rx_accum.push_str(&String::from_utf8_lossy(&buf[..n]));
                        for line in WireCodec::extract_complete_lines(&mut rx_accum) {
                            let _ = ev_tx.send(WorkerEvent::RxLine {
                                port_id: cfg.id.clone(),
                                port_name: cfg.name.clone(),
                                line,
                            });
                        }
                    }
                }
            } else {
                // TX-only serial port blocks cleanly until next message or cancellation
                match tx_rx.blocking_recv() {
                    Some(msg) => {
                        if cfg.direction.can_tx() && port.write_all(&msg).is_ok() {
                            let _ = ev_tx.send(WorkerEvent::TxSent {
                                port_id: cfg.id.clone(),
                                bytes: msg.len(),
                            });
                        }
                    }
                    None => break,
                }
            }
        }
    }
}
