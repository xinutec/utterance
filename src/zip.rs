//! Several files in one, each written as it is made: sound hardly gets smaller by being
//! squeezed, and nothing has to be held until it is whole.

/// The most there can be in all, which is what the format's numbers can say.
const MOST: usize = u32::MAX as usize;

/// Bytes before each file, after it, in the list of them at the end, and after that.
const BEFORE: usize = 30;
const AFTER: usize = 16;
const LISTED: usize = 46;
const END: usize = 22;

/// Needs version 2.0; the name is UTF-8, and sizes come after the file; stored as it is.
const ABOUT: [u16; 3] = [20, (1 << 11) | (1 << 3), 0];

/// Midnight of the first day the format knows, for want of a better one.
const NEVER: [u16; 2] = [0, (1 << 5) | 1];

/// A file that is in it.
struct Entry {
    name: String,
    at: usize,
    size: usize,
    sum: u32,
}

/// An archive being written. What each of these gives back follows what came before.
#[derive(Default)]
pub struct Zip {
    entries: Vec<Entry>,
    at: usize,
}

/// Bytes in an archive of files with these names and sizes, or `None` where that is more
/// than there can be.
pub fn size<'a>(files: impl Iterator<Item = (&'a str, usize)>) -> Option<usize> {
    let all = files.fold(END, |sum, (name, size)| {
        sum + BEFORE + AFTER + LISTED + 2 * name.len() + size
    });
    (all <= MOST).then_some(all)
}

impl Zip {
    /// Begin a file.
    pub fn file(&mut self, name: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(BEFORE + name.len());
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend(ABOUT.iter().chain(&NEVER).flat_map(|n| n.to_le_bytes()));
        // What it sums up to and how long it is, which is not known yet.
        out.extend([0u8; 12]);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name.as_bytes());
        self.entries.push(Entry {
            name: name.to_string(),
            at: self.at,
            size: 0,
            sum: !0,
        });
        self.at += out.len();
        out
    }

    /// More of the file begun last.
    pub fn more(&mut self, bytes: Vec<u8>) -> Vec<u8> {
        if let Some(entry) = self.entries.last_mut() {
            entry.size += bytes.len();
            entry.sum = bytes.iter().fold(entry.sum, |sum, byte| {
                SUMS[((sum ^ u32::from(*byte)) & 0xff) as usize] ^ (sum >> 8)
            });
        }
        self.at += bytes.len();
        bytes
    }

    /// End the file begun last.
    pub fn done(&mut self) -> Vec<u8> {
        let mut out = Vec::with_capacity(AFTER);
        if let Some(entry) = self.entries.last_mut() {
            entry.sum = !entry.sum;
            out.extend(0x0807_4b50u32.to_le_bytes());
            out.extend(entry.sums());
        }
        self.at += out.len();
        out
    }

    /// The list of them all, which ends it.
    pub fn end(self) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in &self.entries {
            out.extend(0x0201_4b50u32.to_le_bytes());
            out.extend(ABOUT[0].to_le_bytes());
            out.extend(ABOUT.iter().chain(&NEVER).flat_map(|n| n.to_le_bytes()));
            out.extend(entry.sums());
            out.extend((entry.name.len() as u16).to_le_bytes());
            // No more about it: no note, one disk, and nothing of any one system.
            out.extend([0u8; 12]);
            out.extend((entry.at as u32).to_le_bytes());
            out.extend(entry.name.as_bytes());
        }
        let count = (self.entries.len() as u16).to_le_bytes();
        let listed = (out.len() as u32).to_le_bytes();
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0u8; 4]);
        out.extend(count);
        out.extend(count);
        out.extend(listed);
        out.extend((self.at as u32).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }
}

impl Entry {
    /// What it sums up to, and its size: squeezed, and as it is, which are the same.
    fn sums(&self) -> impl Iterator<Item = u8> {
        let size = self.size as u32;
        [self.sum, size, size]
            .into_iter()
            .flat_map(u32::to_le_bytes)
    }
}

/// What every byte does to the sum that a file is checked by: CRC-32.
const SUMS: [u32; 256] = {
    let mut sums = [0u32; 256];
    let mut byte = 0;
    while byte < 256 {
        let mut sum = byte as u32;
        let mut bit = 0;
        while bit < 8 {
            sum = (sum >> 1) ^ if sum & 1 == 1 { 0xedb8_8320 } else { 0 };
            bit += 1;
        }
        sums[byte] = sum;
        byte += 1;
    }
    sums
};
