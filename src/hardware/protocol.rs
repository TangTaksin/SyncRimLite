use std::sync::atomic::{AtomicU32, Ordering};

use crate::models::RgbColor;

pub const MAX_SYNC_SCREEN_PACKET_LENGTH: usize = 7 + 255 * 5;

pub const CMD_SET_SYNC_SCREEN: u8 = 0x80;
pub const CMD_READ_DEVICE_INFO: u8 = 0x82;
pub const CMD_SET_LED_EFFECT: u8 = 0x85;
pub const CMD_SET_SECTION_LED: u8 = 0x86;
pub const CMD_SET_BRIGHTNESS: u8 = 0x87;
pub const CMD_SET_OPEN_URL: u8 = 0x93;
pub const CMD_SET_LAMPS_AMOUNT: u8 = 0x95;
pub const CMD_TURN_OFF_LIGHT: u8 = 0x97;

pub struct SyncLightProtocol {
    seq: AtomicU32,
}

impl Default for SyncLightProtocol {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncLightProtocol {
    pub const fn new() -> Self {
        Self {
            seq: AtomicU32::new(1),
        }
    }

    fn next_seq(&self) -> u8 {
        let s = self.seq.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        (((s.wrapping_sub(1)) % 254) + 1) as u8
    }

    #[inline]
    fn compute_checksum(packet_without_checksum: &[u8]) -> u8 {
        let mut sum: u32 = 0;
        for &b in packet_without_checksum {
            sum = sum.wrapping_add(b as u32);
        }
        (sum & 0xFF) as u8
    }

    fn build_rb_packet(&self, cmd: u8, payload: &[u8]) -> Vec<u8> {
        let len = 6 + payload.len();
        let mut buf = vec![0u8; len];
        buf[0] = b'R';
        buf[1] = b'B';
        buf[2] = len as u8;
        buf[3] = self.next_seq();
        buf[4] = cmd;
        buf[5..5 + payload.len()].copy_from_slice(payload);
        buf[len - 1] = Self::compute_checksum(&buf[..len - 1]);
        buf
    }

    pub fn build_read_device_info(&self) -> Vec<u8> {
        self.build_rb_packet(CMD_READ_DEVICE_INFO, &[])
    }

    pub fn build_set_open_url(&self, enable: bool) -> Vec<u8> {
        self.build_rb_packet(CMD_SET_OPEN_URL, &[u8::from(enable)])
    }

    pub fn build_turn_off_light(&self) -> Vec<u8> {
        self.build_rb_packet(CMD_TURN_OFF_LIGHT, &[])
    }

    #[allow(dead_code)]
    pub fn build_set_brightness(&self, brightness: u8) -> Vec<u8> {
        self.build_rb_packet(CMD_SET_BRIGHTNESS, &[brightness])
    }

    #[allow(dead_code)]
    pub fn build_set_led_effect(&self, effect_type: u8, effect_index: u8) -> Vec<u8> {
        self.build_rb_packet(CMD_SET_LED_EFFECT, &[effect_type, effect_index])
    }

    #[allow(dead_code)]
    pub fn build_set_lamps_amount(&self, count: u8) -> Vec<u8> {
        self.build_rb_packet(CMD_SET_LAMPS_AMOUNT, &[count])
    }

    pub fn build_solid_color_section(&self, color: RgbColor, lamps_amount: usize) -> Vec<u8> {
        let count = lamps_amount.clamp(1, 254) as u8;
        if count < 254 {
            let segs = [1, color.r, color.g, color.b, count, count + 1, 0, 0, 0, 254];
            self.build_rb_packet(CMD_SET_SECTION_LED, &segs)
        } else {
            let segs = [1, color.r, color.g, color.b, 254];
            self.build_rb_packet(CMD_SET_SECTION_LED, &segs)
        }
    }

    #[cfg(test)]
    pub fn build_sync_screen_frame(&self, leds: &[RgbColor], clear_unused_tail: bool) -> Vec<u8> {
        let mut tmp = [0u8; MAX_SYNC_SCREEN_PACKET_LENGTH];
        let len = self.write_sync_screen_frame(leds, clear_unused_tail, &mut tmp);
        tmp[..len].to_vec()
    }

    pub fn write_sync_screen_frame(
        &self,
        leds: &[RgbColor],
        clear_unused_tail: bool,
        destination: &mut [u8],
    ) -> usize {
        let count = leds.len().min(254);
        if count == 0 {
            assert!(destination.len() >= 6, "Destination too small");
            destination[0] = b'R';
            destination[1] = b'B';
            destination[2] = 6;
            destination[3] = self.next_seq();
            destination[4] = CMD_TURN_OFF_LIGHT;
            destination[5] = Self::compute_checksum(&destination[..5]);
            return 6;
        }

        let add_tail = clear_unused_tail && count < 254;
        let max_len = 7 + (count + usize::from(add_tail)) * 5;
        assert!(destination.len() >= max_len, "Destination too small");

        let mut seg_pos = 0usize;
        let mut i = 0usize;
        while i < count {
            let c = leds[i];
            let start = (i + 1) as u8;
            let mut end = start;
            while i + 1 < count && leds[i + 1] == c {
                i += 1;
                end = (i + 1) as u8;
            }

            destination[6 + seg_pos] = start;
            destination[6 + seg_pos + 1] = c.r;
            destination[6 + seg_pos + 2] = c.g;
            destination[6 + seg_pos + 3] = c.b;
            destination[6 + seg_pos + 4] = end;
            seg_pos += 5;
            i += 1;
        }

        if add_tail {
            destination[6 + seg_pos] = (count + 1) as u8;
            destination[6 + seg_pos + 1] = 0;
            destination[6 + seg_pos + 2] = 0;
            destination[6 + seg_pos + 3] = 0;
            destination[6 + seg_pos + 4] = 254;
            seg_pos += 5;
        }

        let total_len = 7 + seg_pos;
        destination[0] = b'S';
        destination[1] = b'C';
        destination[2] = ((total_len >> 8) & 0xFF) as u8;
        destination[3] = (total_len & 0xFF) as u8;
        destination[4] = self.next_seq();
        destination[5] = CMD_SET_SYNC_SCREEN;
        destination[total_len - 1] = Self::compute_checksum(&destination[..total_len - 1]);
        total_len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_screen_frame_rle_merges_identical_leds() {
        let proto = SyncLightProtocol::new();
        let leds = [RgbColor::new(255, 150, 0); 65];
        let pkt = proto.build_sync_screen_frame(&leds, true);
        // Header (6) + 2 segments (10) + checksum (1) = 17 bytes
        assert_eq!(pkt.len(), 17);
        assert_eq!(&pkt[0..2], b"SC");
        assert_eq!(pkt[2], 0);
        assert_eq!(pkt[3], 17);
        assert_eq!(pkt[4], 2);
        assert_eq!(pkt[5], CMD_SET_SYNC_SCREEN);
        assert_eq!(&pkt[6..11], &[1, 255, 150, 0, 65]);
        assert_eq!(&pkt[11..16], &[66, 0, 0, 0, 254]);
        let expected_sum: u8 = pkt[..16].iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        assert_eq!(pkt[16], expected_sum);
    }

    #[test]
    fn solid_color_section_includes_tail_clear() {
        let proto = SyncLightProtocol::new();
        let pkt = proto.build_solid_color_section(RgbColor::new(10, 20, 30), 65);
        assert_eq!(pkt.len(), 16);
        assert_eq!(&pkt[0..2], b"RB");
        assert_eq!(pkt[2], 16);
        assert_eq!(pkt[4], CMD_SET_SECTION_LED);
        assert_eq!(&pkt[5..15], &[1, 10, 20, 30, 65, 66, 0, 0, 0, 254]);
    }
}
