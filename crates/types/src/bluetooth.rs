#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BluetoothDevice {
    pub name: String,
    pub address: String,
    pub connected: bool,
    pub has_output: bool,
    pub has_input: bool,
}

/// Extracts a Bluetooth MAC address from a CoreAudio route UID and normalises it to
/// uppercase, hyphen-separated octets.
pub fn address_from_audio_uid(uid: &str) -> Option<String> {
    let uid = uid.trim();
    if let Some((address, direction)) = uid.rsplit_once(':')
        && (direction.eq_ignore_ascii_case("input") || direction.eq_ignore_ascii_case("output"))
        && let Some(address) = canonical_address(address)
    {
        return Some(address);
    }
    let prefix = uid.get(.."bluetooth".len())?;
    if !prefix.eq_ignore_ascii_case("bluetooth") {
        return None;
    }
    let suffix = &uid["bluetooth".len()..];
    [17, 12].into_iter().find_map(|length| {
        suffix
            .as_bytes()
            .windows(length)
            .enumerate()
            .find_map(|(start, _)| {
                let end = start + length;
                if start
                    .checked_sub(1)
                    .is_some_and(|before| suffix.as_bytes()[before].is_ascii_alphanumeric())
                    || suffix
                        .as_bytes()
                        .get(end)
                        .is_some_and(u8::is_ascii_alphanumeric)
                {
                    return None;
                }
                canonical_address(suffix.get(start..end)?)
            })
    })
}

pub fn canonical_address(value: &str) -> Option<String> {
    parse_address_at(value.as_bytes(), 0).filter(|_| {
        let separator_count = value
            .bytes()
            .filter(|byte| *byte == b'-' || *byte == b':')
            .count();
        (value.len() == 12 && separator_count == 0) || (value.len() == 17 && separator_count == 5)
    })
}

fn parse_address_at(value: &[u8], start: usize) -> Option<String> {
    let mut octets = [0_u8; 6];
    let mut index = start;

    for (octet_index, octet) in octets.iter_mut().enumerate() {
        let high = hex_value(*value.get(index)?)?;
        let low = hex_value(*value.get(index + 1)?)?;
        *octet = (high << 4) | low;
        index += 2;

        if octet_index != 5 {
            match value.get(index).copied()? {
                b'-' | b':' => index += 1,
                byte if hex_value(byte).is_some() => {}
                _ => return None,
            }
        }
    }

    Some(
        octets
            .iter()
            .map(|octet| format!("{octet:02X}"))
            .collect::<Vec<_>>()
            .join("-"),
    )
}

fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::address_from_audio_uid;

    #[test]
    fn recognises_native_bluetooth_route_uids() {
        let expected = Some("08-00-27-10-20-3A".to_owned());
        assert_eq!(address_from_audio_uid("08-00-27-10-20-3a:input"), expected);
        assert_eq!(address_from_audio_uid("08:00:27:10:20:3A:output"), expected);
        assert_eq!(address_from_audio_uid("08:00:27:10:20:3A:Output"), expected);
        assert_eq!(
            address_from_audio_uid("BluetoothAudioDevice: 08-00-27-10-20-3a"),
            expected
        );
        assert_eq!(
            address_from_audio_uid("Bluetooth:08-00-27-10-20-3a:input"),
            expected
        );
        assert_eq!(address_from_audio_uid("USB:08-00-27-10-20-3A:input"), None);
        assert_eq!(
            address_from_audio_uid("VirtualBluetooth:08002710203aff"),
            None
        );
        assert_eq!(address_from_audio_uid("Bluetooth:08002710203aff"), None);
    }
}
