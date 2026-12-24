//! Des identifiants tirés au sort.

use rand::RngExt;

/// Sans les caractères qu'on confond : l'adresse d'un parcours se lit et se recopie.
const LETTERS: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";

/// L'identifiant d'un parcours, dans son adresse.
pub fn short() -> String {
    let mut random = rand::rng();
    (0..10).map(|_| char::from(LETTERS[random.random_range(0..LETTERS.len())])).collect()
}

/// Un secret : 256 bits, en hexadécimal.
pub fn secret() -> String {
    rand::random::<[u8; 32]>().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// La longueur d'un UUID écrit.
pub const UUID: usize = 36;

/// Un UUID version 4 : le nom d'une session de Claude Code.
pub fn uuid() -> String {
    let mut bytes = rand::random::<[u8; 16]>();
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    [&hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]].join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_uuid_a_la_forme_attendue() {
        let uuid = uuid();
        assert_eq!(uuid.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
        assert_eq!((uuid.len(), uuid.as_bytes()[14]), (UUID, b'4'));
        assert!(b"89ab".contains(&uuid.as_bytes()[19]));
    }
}
