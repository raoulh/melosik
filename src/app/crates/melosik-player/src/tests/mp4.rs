//! MP4 files built around the audio of a fixture.

pub(super) fn boxed(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(body.len() + 8).unwrap();
    [&len.to_be_bytes(), &name[..], body].concat()
}

fn words(w: &[usize]) -> Vec<u8> {
    w.iter()
        .flat_map(|n| u32::try_from(*n).unwrap().to_be_bytes())
        .collect()
}

/// The first box `name` of `file`, its header included.
fn found<'a>(file: &'a [u8], name: &[u8; 4]) -> &'a [u8] {
    let at = file.windows(4).position(|w| w == name).unwrap() - 4;
    let len = u32::from_be_bytes(file[at..at + 4].try_into().unwrap());
    &file[at..at + len as usize]
}

fn be32(b: &[u8]) -> usize {
    u32::from_be_bytes(b[..4].try_into().unwrap()) as usize
}

const PER_CHUNK: usize = 4;

#[derive(Clone)]
pub(super) struct M4a<'a> {
    pub file: &'a [u8],
    pub samples: Vec<&'a [u8]>,
    /// Length of every sample but the last.
    pub delta: usize,
    pub last: usize,
    /// Start of the edit list, in samples of audio.
    pub edit: Option<usize>,
    /// Value of `iTunSMPB`.
    pub tag: Option<String>,
    /// An `ilst` without a tag.
    pub empty_ilst: bool,
    /// Empty `free` boxes before the audio.
    pub empty: usize,
    /// Bytes of the `mdat` before the first chunk.
    pub before: usize,
    /// Bytes of a track of text whose only chunk comes first.
    pub other: usize,
    pub co64: bool,
}

impl<'a> M4a<'a> {
    /// The audio of `file`, whose samples follow one another, and nothing on its edges.
    pub(super) fn of(file: &'a [u8]) -> Self {
        let sizes = &found(file, b"stsz")[20..];
        let mut audio = &file[be32(&found(file, b"stco")[16..])..];
        let mut samples = Vec::new();
        for size in sizes.chunks(4) {
            let (sample, rest) = audio.split_at(be32(size));
            samples.push(sample);
            audio = rest;
        }
        let delta = be32(&found(file, b"stts")[20..]);
        Self {
            file,
            samples,
            delta,
            last: delta,
            edit: None,
            tag: None,
            empty_ilst: false,
            empty: 0,
            before: 0,
            other: 0,
            co64: false,
        }
    }

    pub(super) fn whole(&self) -> Vec<u8> {
        [self.head(0), self.audio(0)].concat()
    }

    fn audio(&self, from: usize) -> Vec<u8> {
        let mut audio = vec![0x55; self.before + self.other];
        audio.extend(self.samples[from..].concat());
        audio
    }

    /// Everything before the audio, the header of the `mdat` included.
    pub(super) fn head(&self, from: usize) -> Vec<u8> {
        let len = self.boxes(from, 0).len();
        let mut head = self.boxes(from, len + 8);
        let audio = self.before + self.other + self.samples.iter().map(|s| s.len()).sum::<usize>();
        head.extend(words(&[audio + 8]));
        head.extend(b"mdat");
        head
    }

    fn boxes(&self, from: usize, audio: usize) -> Vec<u8> {
        let mut moov = found(self.file, b"mvhd").to_vec();
        if self.other > 0 {
            moov.extend(self.text(audio + self.before));
        }
        moov.extend(self.sound(from, audio + self.before + self.other));
        let mut ilst = Vec::new();
        if let Some(value) = &self.tag {
            let field = |name: &[u8; 4], text: &[u8]| boxed(name, &[&[0; 4], text].concat());
            ilst = boxed(
                b"----",
                &[
                    field(b"mean", b"com.apple.iTunes"),
                    field(b"name", b"iTunSMPB"),
                    boxed(b"data", &[&words(&[1, 0]), value.as_bytes()].concat()),
                ]
                .concat(),
            );
        }
        if self.tag.is_some() || self.empty_ilst {
            let handler = boxed(b"hdlr", b"\0\0\0\0\0\0\0\0mdirappl\0\0\0\0\0\0\0\0\0");
            let meta = [&[0; 4], &handler[..], &boxed(b"ilst", &ilst)].concat();
            moov.extend(boxed(b"udta", &boxed(b"meta", &meta)));
        }
        let mut out = found(self.file, b"ftyp").to_vec();
        out.extend(boxed(b"moov", &moov));
        out.extend(boxed(b"free", &[]).repeat(self.empty));
        out
    }

    fn sound(&self, from: usize, audio: usize) -> Vec<u8> {
        let total = self.delta * (self.samples.len() - 1) + self.last;
        let rate = be32(&found(self.file, b"mdhd")[20..]);
        let left = &self.samples[from..];
        let mut chunks = vec![0];
        let mut at = audio;
        for (i, sample) in left.iter().enumerate() {
            if i % PER_CHUNK == 0 {
                chunks.push(at);
                chunks[0] += 1;
            }
            at += sample.len();
        }
        let offsets = if self.co64 {
            let wide: Vec<usize> = chunks[1..].iter().flat_map(|at| [0, *at]).collect();
            boxed(b"co64", &words(&[&[0, chunks[0]], &wide[..]].concat()))
        } else {
            boxed(b"stco", &words(&[&[0], &chunks[..]].concat()))
        };
        let mut runs = vec![0, 1, 1, PER_CHUNK, 1];
        if left.len() % PER_CHUNK > 0 {
            runs[1] = 2;
            runs.extend([chunks[0], left.len() % PER_CHUNK, 1]);
        }
        let mut sizes = vec![0, 0, left.len()];
        sizes.extend(left.iter().map(|s| s.len()));
        let stbl = [
            found(self.file, b"stsd").to_vec(),
            boxed(
                b"stts",
                &words(&[0, 2, left.len() - 1, self.delta, 1, self.last]),
            ),
            boxed(b"stsc", &words(&runs)),
            boxed(b"stsz", &words(&sizes)),
            offsets,
        ]
        .concat();
        let minf = [found(self.file, b"smhd").to_vec(), boxed(b"stbl", &stbl)].concat();
        let mdia = [
            boxed(b"mdhd", &words(&[0, 0, 0, rate, total, 0x55c4_0000])),
            found(self.file, b"hdlr").to_vec(),
            boxed(b"minf", &minf),
        ]
        .concat();
        let mut trak = found(self.file, b"tkhd").to_vec();
        if let Some(start) = self.edit {
            let list = words(&[0, 1, total - start, start, 0x1_0000]);
            trak.extend(boxed(b"edts", &boxed(b"elst", &list)));
        }
        trak.extend(boxed(b"mdia", &mdia));
        boxed(b"trak", &trak)
    }

    /// A track of one sample of text, as the chapters of a book.
    fn text(&self, at: usize) -> Vec<u8> {
        let mut tkhd = found(self.file, b"tkhd").to_vec();
        tkhd[20..24].copy_from_slice(&9u32.to_be_bytes());
        let mut entry = vec![0; 8];
        entry[7] = 1;
        entry.extend([0; 43]);
        let stbl = [
            boxed(b"stsd", &[words(&[0, 1]), boxed(b"text", &entry)].concat()),
            boxed(b"stts", &words(&[0, 1, 1, 1000])),
            boxed(b"stsc", &words(&[0, 1, 1, 1, 1])),
            boxed(b"stsz", &words(&[0, self.other, 1])),
            boxed(b"stco", &words(&[0, 1, at])),
        ]
        .concat();
        let mdia = [
            boxed(b"mdhd", &words(&[0, 0, 0, 1000, 1000, 0x55c4_0000])),
            boxed(b"hdlr", b"\0\0\0\0\0\0\0\0text\0\0\0\0\0\0\0\0\0\0\0\0\0"),
            boxed(b"minf", &boxed(b"stbl", &stbl)),
        ]
        .concat();
        boxed(b"trak", &[tkhd, boxed(b"mdia", &mdia)].concat())
    }
}
