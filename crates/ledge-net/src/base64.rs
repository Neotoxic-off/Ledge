//! Base64, for signing in over HTTP and IMAP.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const GROUP_BYTES: usize = 3;
const GROUP_CHARS: usize = 4;
const CHAR_BITS: usize = 6;
const CHAR_MASK: u32 = 0x3F;

pub(crate) fn encode(input: &[u8]) -> String {
    input.chunks(GROUP_BYTES).flat_map(encode_group).collect()
}

fn encode_group(chunk: &[u8]) -> [char; GROUP_CHARS] {
    let byte = |index: usize| chunk.get(index).copied().unwrap_or(0);
    let bits = u32::from_be_bytes([0, byte(0), byte(1), byte(2)]);
    std::array::from_fn(|position| {
        if position > chunk.len() {
            return '=';
        }
        let shift = CHAR_BITS * (GROUP_CHARS - 1 - position);
        char::from(ALPHABET[((bits >> shift) & CHAR_MASK) as usize])
    })
}

#[cfg(test)]
mod tests {
    use super::encode;

    #[test]
    fn encode_pads_every_length() {
        for (input, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(encode(input.as_bytes()), expected);
        }
    }
}
