use eframe::egui::Ui;
use std::net::{Ipv4Addr, UdpSocket};

#[derive(Default)]
pub(super) struct Wake {
    address: String,
    result: String,
}

fn packet(address: &str) -> Option<[u8; 102]> {
    let parts = address
        .trim()
        .split([':', '-'])
        .map(|p| {
            if p.len() != 2 || !p.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            u8::from_str_radix(p, 16).ok()
        })
        .collect::<Option<Vec<_>>>()?;
    let mac: [u8; 6] = parts.try_into().ok()?;
    if mac == [0; 6] || mac[0] & 1 != 0 {
        return None;
    }
    let mut data = [0xff; 102];
    for chunk in data[6..].as_chunks_mut::<6>().0 {
        chunk.copy_from_slice(&mac);
    }
    Some(data)
}
fn wake(address: &str) -> Result<(), String> {
    let data = packet(address).ok_or("Enter a unicast MAC such as 02:11:22:33:44:55")?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    socket
        .send_to(&data, (Ipv4Addr::BROADCAST, 9))
        .map_err(|e| e.to_string())?;
    Ok(())
}
impl Wake {
    pub fn ui(&mut self, ui: &mut Ui) {
        ui.collapsing("Wake-on-LAN",|ui|{
            ui.label("Enter the MAC of an authorized computer on this LAN. Hardware wake must be enabled.");
            ui.horizontal_wrapped(|ui|{
                ui.text_edit_singleline(&mut self.address);
                if ui.button("Send wake packet").clicked(){
                    self.result=match wake(&self.address){Ok(())=>"Sent locally. Device wake is unconfirmed.".into(),Err(e)=>e};
                }
            });
            ui.label(&self.result);
        });
    }
}

#[test]
fn magic_packet_layout_and_invalid_addresses() {
    let data = packet("02-11-22-33-44-55").unwrap();
    assert_eq!(&data[..6], &[255; 6]);
    assert_eq!(data[6..], [2, 17, 34, 51, 68, 85].repeat(16));
    for invalid in [
        "00:00:00:00:00:00",
        "ff:ff:ff:ff:ff:ff",
        "ab:cd",
        "02:gg:22:33:44:55",
    ] {
        assert!(packet(invalid).is_none());
    }
}
