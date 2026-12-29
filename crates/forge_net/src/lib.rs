//! BlockForge P2P multiplayer lobby protocol & peer state replication.
//!
//! Designed to run over WebRTC DataChannels, LAN UDP/WebSockets, or in-process
//! mock transports with identical JSON wire packets ([`NetPacket`]).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t")]
pub enum NetPacket {
    Hello {
        peer_id: String,
        name: String,
        color: [u8; 3],
        room: String,
    },
    Pose {
        peer_id: String,
        pos3d: [f32; 3],
        rot_y: f32,
        pos2d: [f32; 2],
    },
    Chat {
        peer_id: String,
        name: String,
        text: String,
    },
    Emote {
        peer_id: String,
        emoji: String,
    },
    RenderMode {
        peer_id: String,
        mode: String,
    },
    Custom {
        peer_id: String,
        channel: String,
        payload: String,
    },
    Leave {
        peer_id: String,
    },
}

impl NetPacket {
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| e.to_string())
    }

    pub fn from_json(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct PeerState {
    pub peer_id: String,
    pub name: String,
    pub color: [u8; 3],
    pub pos3d: [f32; 3],
    pub target_pos3d: [f32; 3],
    pub rot_y: f32,
    pub target_rot_y: f32,
    pub pos2d: [f32; 2],
    pub chat: Option<(String, f32)>,
    pub emote: Option<(String, f32)>,
}

impl PeerState {
    pub fn new(peer_id: String, name: String, color: [u8; 3]) -> Self {
        Self {
            peer_id,
            name,
            color,
            pos3d: [0.0, 0.0, 2.2],
            target_pos3d: [0.0, 0.0, 2.2],
            rot_y: 0.0,
            target_rot_y: 0.0,
            pos2d: [0.0, 0.0],
            chat: None,
            emote: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LobbySession {
    pub my_id: String,
    pub my_name: String,
    pub my_color: [u8; 3],
    pub room: Option<String>,
    pub peers: HashMap<String, PeerState>,
    pub outbox: Vec<NetPacket>,
    pub last_custom_msg: String,
    pub received_events: Vec<(String, String)>,
    pub chat_log: Vec<(String, String)>,
}

impl Default for LobbySession {
    fn default() -> Self {
        Self::new("peer-local", "Player", [80, 185, 255])
    }
}

impl LobbySession {
    pub fn new(my_id: impl Into<String>, my_name: impl Into<String>, my_color: [u8; 3]) -> Self {
        Self {
            my_id: my_id.into(),
            my_name: my_name.into(),
            my_color,
            room: None,
            peers: HashMap::new(),
            outbox: Vec::new(),
            last_custom_msg: String::new(),
            received_events: Vec::new(),
            chat_log: Vec::new(),
        }
    }

    pub fn join(&mut self, room: impl Into<String>) {
        let room = room.into();
        self.room = Some(room.clone());
        self.outbox.push(NetPacket::Hello {
            peer_id: self.my_id.clone(),
            name: self.my_name.clone(),
            color: self.my_color,
            room,
        });
    }

    pub fn leave(&mut self) {
        if self.room.take().is_some() {
            self.outbox.push(NetPacket::Leave {
                peer_id: self.my_id.clone(),
            });
            self.peers.clear();
        }
    }

    pub fn send_pose(&mut self, pos3d: [f32; 3], rot_y: f32, pos2d: [f32; 2]) {
        if self.room.is_some() {
            self.outbox.push(NetPacket::Pose {
                peer_id: self.my_id.clone(),
                pos3d,
                rot_y,
                pos2d,
            });
        }
    }

    pub fn send_chat(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.chat_log.push((self.my_name.clone(), text.clone()));
        if self.room.is_some() {
            self.outbox.push(NetPacket::Chat {
                peer_id: self.my_id.clone(),
                name: self.my_name.clone(),
                text,
            });
        }
    }

    pub fn send_emote(&mut self, emoji: impl Into<String>) {
        if self.room.is_some() {
            self.outbox.push(NetPacket::Emote {
                peer_id: self.my_id.clone(),
                emoji: emoji.into(),
            });
        }
    }

    pub fn send_custom(&mut self, channel: impl Into<String>, payload: impl Into<String>) {
        if self.room.is_some() {
            self.outbox.push(NetPacket::Custom {
                peer_id: self.my_id.clone(),
                channel: channel.into(),
                payload: payload.into(),
            });
        }
    }

    pub fn drain_outbox(&mut self) -> Vec<NetPacket> {
        std::mem::take(&mut self.outbox)
    }

    pub fn handle_packet(&mut self, pkt: NetPacket) {
        match pkt {
            NetPacket::Hello { peer_id, name, color, .. } => {
                if peer_id == self.my_id {
                    return;
                }
                self.peers
                    .entry(peer_id.clone())
                    .and_modify(|p| {
                        p.name = name.clone();
                        p.color = color;
                    })
                    .or_insert_with(|| PeerState::new(peer_id, name, color));
            }
            NetPacket::Pose { peer_id, pos3d, rot_y, pos2d } => {
                if peer_id == self.my_id {
                    return;
                }
                let p = self
                    .peers
                    .entry(peer_id.clone())
                    .or_insert_with(|| PeerState::new(peer_id.clone(), peer_id, [120, 210, 180]));
                p.target_pos3d = pos3d;
                p.target_rot_y = rot_y;
                p.pos2d = pos2d;
            }
            NetPacket::Chat { peer_id, name, text } => {
                self.chat_log.push((name.clone(), text.clone()));
                if let Some(p) = self.peers.get_mut(&peer_id) {
                    p.chat = Some((text, 4.5));
                }
            }
            NetPacket::Emote { peer_id, emoji } => {
                if let Some(p) = self.peers.get_mut(&peer_id) {
                    p.emote = Some((emoji, 2.5));
                }
            }
            NetPacket::RenderMode { mode, .. } => {
                self.received_events.push(("net:render_mode".into(), mode));
            }
            NetPacket::Custom { channel, payload, .. } => {
                self.last_custom_msg = payload.clone();
                self.received_events.push((format!("net:{channel}"), payload));
            }
            NetPacket::Leave { peer_id } => {
                self.peers.remove(&peer_id);
            }
        }
    }

    /// Smoothly interpolate remote peer positions and decay chat/emote bubbles.
    pub fn tick(&mut self, dt: f32) {
        let alpha = (dt * 12.0).clamp(0.0, 1.0);
        for p in self.peers.values_mut() {
            for k in 0..3 {
                p.pos3d[k] += (p.target_pos3d[k] - p.pos3d[k]) * alpha;
            }
            p.rot_y += (p.target_rot_y - p.rot_y) * alpha;
            if let Some((_, ttl)) = &mut p.chat {
                *ttl -= dt;
                if *ttl <= 0.0 {
                    p.chat = None;
                }
            }
            if let Some((_, ttl)) = &mut p.emote {
                *ttl -= dt;
                if *ttl <= 0.0 {
                    p.emote = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_peers_sync_pose_chat_and_custom_messages() {
        let mut host = LobbySession::new("p1", "Host", [70, 180, 255]);
        let mut guest = LobbySession::new("p2", "Guest", [250, 120, 90]);

        host.join("gallery-01");
        guest.join("gallery-01");
        for pkt in host.drain_outbox() {
            let wire = serde_json::to_string(&pkt).unwrap();
            guest.handle_packet(serde_json::from_str(&wire).unwrap());
        }
        for pkt in guest.drain_outbox() {
            let wire = serde_json::to_string(&pkt).unwrap();
            host.handle_packet(serde_json::from_str(&wire).unwrap());
        }
        assert_eq!(host.peers.len(), 1);
        assert_eq!(guest.peers.len(), 1);

        guest.send_pose([2.0, 0.0, -1.0], 90.0, [10.0, 20.0]);
        guest.send_chat("模型好帥！");
        guest.send_custom("wave", "hello");
        for pkt in guest.drain_outbox() {
            host.handle_packet(pkt);
        }
        host.tick(0.5);
        let p2 = host.peers.get("p2").unwrap();
        assert!(p2.pos3d[0] > 1.5);
        assert_eq!(p2.chat.as_ref().unwrap().0, "模型好帥！");
        assert_eq!(host.last_custom_msg, "hello");
    }
}
