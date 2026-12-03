use std::collections::{HashMap, HashSet};

use deadlock_data::{Error, Result};

use crate::binary_reader::{MAX_VALUE_COUNT, check_count, check_depth, checked_total};
use crate::kv3_value::{Kv3Document, Kv3Kind, Kv3Value, TRAILER};

#[derive(Default)]
struct ScalarStreams {
    bytes: Vec<u8>,
    shorts: Vec<u8>,
    integers: Vec<u8>,
    doubles: Vec<u8>,
}

impl ScalarStreams {
    fn append(&self, output: &mut Vec<u8>, force_alignment: bool) {
        for (bytes, width) in [
            (&self.bytes, 1),
            (&self.shorts, 2),
            (&self.integers, 4),
            (&self.doubles, 8),
        ] {
            if force_alignment || !bytes.is_empty() {
                output.resize(output.len().next_multiple_of(width), 0);
                output.extend_from_slice(bytes);
            }
        }
    }
}

#[derive(Default)]
struct Encoder {
    version: u8,
    primary: ScalarStreams,
    auxiliary: ScalarStreams,
    types: Vec<u8>,
    object_lengths: Vec<u8>,
    strings: Vec<u8>,
    identifiers: HashMap<String, i32>,
    blobs: Vec<u8>,
    blob_lengths: Vec<u8>,
    object_count: usize,
    array_count: usize,
    value_count: usize,
    value_bytes: usize,
}

impl Encoder {
    fn string_id(&mut self, value: &str) -> Result<i32> {
        self.value_bytes = checked_total([self.value_bytes, value.len()])?;
        if value.is_empty() {
            return Ok(-1);
        }
        if value.contains('\0') {
            return Err(Error::new("KV3 string contains a null byte"));
        }
        if let Some(id) = self.identifiers.get(value) {
            return Ok(*id);
        }
        let id = i32::try_from(self.identifiers.len())?;
        self.identifiers.insert(value.into(), id);
        self.strings.extend_from_slice(value.as_bytes());
        self.strings.push(0);
        Ok(id)
    }

    fn scalar(&mut self, bytes: &[u8], auxiliary: bool) {
        let lane = if auxiliary {
            &mut self.auxiliary
        } else {
            &mut self.primary
        };
        let stream = if self.version == 0 {
            &mut self.types
        } else {
            match bytes.len() {
                1 => &mut lane.bytes,
                2 => &mut lane.shorts,
                4 => &mut lane.integers,
                _ => &mut lane.doubles,
            }
        };
        stream.extend_from_slice(bytes);
    }

    fn write_value(
        &mut self,
        node: &Kv3Value,
        depth: usize,
        typed: bool,
        auxiliary: bool,
    ) -> Result<()> {
        check_depth(depth)?;
        self.value_count += 1;
        if self.value_count > MAX_VALUE_COUNT {
            return Err(Error::new("KV3 value count exceeds the limit"));
        }
        if !typed {
            node.flag.write_type(&mut self.types, node.tag);
        }
        match (&node.kind, node.tag) {
            (Kv3Kind::Null, 1)
            | (Kv3Kind::Boolean(true), 13)
            | (Kv3Kind::Boolean(false), 14)
            | (Kv3Kind::Signed(0), 15)
            | (Kv3Kind::Signed(1), 16) => (),
            (Kv3Kind::Float64(bits), 17 | 18) if *bits == f64::from(node.tag - 17).to_bits() => (),
            (Kv3Kind::Boolean(value), 2) => self.scalar(&[u8::from(*value)], auxiliary),
            (Kv3Kind::Signed(value), 3) => self.scalar(&value.to_le_bytes(), auxiliary),
            (Kv3Kind::Unsigned(value), 4) | (Kv3Kind::Float64(value), 5) => {
                self.scalar(&value.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Float32(value), 19) => self.scalar(&value.to_le_bytes(), auxiliary),
            (Kv3Kind::Signed(value), 11) => {
                self.scalar(&i32::try_from(*value)?.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Unsigned(value), 12) => {
                self.scalar(&u32::try_from(*value)?.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Signed(value), 20) => {
                self.scalar(&i16::try_from(*value)?.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Unsigned(value), 21) => {
                self.scalar(&u16::try_from(*value)?.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Signed(value), 22) => {
                self.scalar(&i8::try_from(*value)?.to_le_bytes(), auxiliary);
            }
            (Kv3Kind::Unsigned(value), 23) => self.scalar(&[u8::try_from(*value)?], auxiliary),
            (Kv3Kind::String(value), 6) => {
                let id = self.string_id(value)?;
                self.scalar(&id.to_le_bytes(), false);
            }
            (Kv3Kind::Blob(bytes), 7) => self.write_blob(bytes)?,
            (Kv3Kind::Array(values), 8 | 10 | 24 | 25) => self.write_array(node, values, depth)?,
            (Kv3Kind::Object(fields), 9) => self.write_object(fields, depth)?,
            _ => return Err(Error::new("KV3 value differs from its type tag")),
        }
        Ok(())
    }

    fn write_blob(&mut self, bytes: &[u8]) -> Result<()> {
        self.value_bytes = checked_total([self.value_bytes, bytes.len()])?;
        let length = u32::try_from(bytes.len())?.to_le_bytes();
        if self.version <= 1 {
            self.scalar(&length, false);
            if self.version == 0 {
                self.types.extend_from_slice(bytes);
            } else {
                self.primary.bytes.extend_from_slice(bytes);
            }
        } else {
            self.blob_lengths.extend_from_slice(&length);
            self.blobs.extend_from_slice(bytes);
        }
        Ok(())
    }

    fn write_array(&mut self, node: &Kv3Value, values: &[Kv3Value], depth: usize) -> Result<()> {
        self.array_count += 1;
        check_count(values.len())?;
        if node.tag >= 24 {
            self.scalar(&[u8::try_from(values.len())?], false);
        } else {
            self.scalar(&u32::try_from(values.len())?.to_le_bytes(), false);
        }
        if let Some((tag, flag)) = node.element_type {
            flag.write_type(&mut self.types, tag);
            if values
                .iter()
                .any(|value| (value.tag, value.flag) != (tag, flag))
            {
                return Err(Error::new("KV3 array member has an incorrect type"));
            }
        }
        for value in values {
            self.write_value(
                value,
                depth + 1,
                node.element_type.is_some(),
                node.tag == 25,
            )?;
        }
        Ok(())
    }

    fn write_object(&mut self, fields: &[(String, Kv3Value)], depth: usize) -> Result<()> {
        self.object_count += 1;
        check_count(fields.len())?;
        let count = u32::try_from(fields.len())?.to_le_bytes();
        if self.version == 5 {
            self.object_lengths.extend_from_slice(&count);
        } else {
            self.scalar(&count, false);
        }
        let mut names = HashSet::new();
        for (name, child) in fields {
            if name.is_empty() || !names.insert(name) {
                return Err(Error::new(
                    "KV3 object has an empty or duplicate field name",
                ));
            }
            let id = self.string_id(name)?;
            self.scalar(&id.to_le_bytes(), false);
            self.write_value(child, depth + 1, false, false)?;
        }
        Ok(())
    }

    fn legacy_bytes(&mut self, document: &Kv3Document, string_count: [u8; 4]) -> Vec<u8> {
        let mut output = Vec::new();
        output.extend_from_slice(b"VKV\x03");
        output.extend_from_slice(&crate::kv3_legacy::RAW_ENCODING);
        output.extend_from_slice(&document.format);
        output.extend_from_slice(&string_count);
        output.append(&mut self.strings);
        output.append(&mut self.types);
        output.extend_from_slice(&u32::MAX.to_le_bytes());
        output
    }

    fn write_v5_header(
        &self,
        output: &mut Vec<u8>,
        first_size: usize,
        second_size: usize,
    ) -> Result<()> {
        write_counts(
            output,
            &[
                first_size,
                0,
                second_size,
                0,
                self.primary.bytes.len(),
                self.primary.shorts.len() / 2,
                self.primary.integers.len() / 4,
                self.primary.doubles.len() / 8,
                0,
                self.object_count,
                self.array_count,
                0,
            ],
        )
    }

    fn finish(mut self, document: &Kv3Document) -> Result<Vec<u8>> {
        let mut output = Vec::new();
        let string_count = u32::try_from(self.identifiers.len())?.to_le_bytes();
        if self.version == 0 {
            return Ok(self.legacy_bytes(document, string_count));
        }
        output.extend_from_slice(&[self.version, 0x33, 0x56, 0x4b]);
        output.extend_from_slice(&document.format);
        output.extend_from_slice(&0_u32.to_le_bytes());
        let mut first = Vec::new();
        let mut second = Vec::new();
        let type_size = self.types.len()
            + if self.version == 5 {
                0
            } else {
                self.strings.len()
            };
        let first_streams = if self.version == 5 {
            self.strings.append(&mut self.auxiliary.bytes);
            self.auxiliary.bytes = std::mem::take(&mut self.strings);
            self.auxiliary.integers.splice(0..0, string_count);
            self.auxiliary.append(&mut first, false);
            second.append(&mut self.object_lengths);
            self.primary.append(&mut second, false);
            &self.auxiliary
        } else {
            self.primary.integers.splice(0..0, string_count);
            self.primary.append(&mut first, true);
            &self.primary
        };
        let payload = if self.version == 5 {
            &mut second
        } else {
            &mut first
        };
        if self.version < 5 {
            payload.extend_from_slice(&self.strings);
        }
        payload.append(&mut self.types);
        payload.extend_from_slice(&self.blob_lengths);
        payload.extend_from_slice(&TRAILER.to_le_bytes());
        let size = checked_total([first.len(), second.len()])?;
        if self.version > 1 {
            output.extend_from_slice(&0_u32.to_le_bytes());
        }
        write_counts(
            &mut output,
            &[
                first_streams.bytes.len(),
                first_streams.integers.len() / 4,
                first_streams.doubles.len() / 8,
            ],
        )?;
        if self.version == 1 {
            write_counts(&mut output, &[size])?;
        } else {
            write_counts(&mut output, &[type_size])?;
            let (objects, arrays) = if self.version == 5 {
                (0, 0)
            } else {
                (self.object_count, self.array_count)
            };
            output.extend_from_slice(&u16::try_from(objects)?.to_le_bytes());
            output.extend_from_slice(&u16::try_from(arrays)?.to_le_bytes());
            write_counts(
                &mut output,
                &[
                    size,
                    if self.version == 5 { 0 } else { size },
                    self.blob_lengths.len() / 4,
                    self.blobs.len(),
                ],
            )?;
            if self.version >= 4 {
                write_counts(&mut output, &[first_streams.shorts.len() / 2, 0])?;
            }
            if self.version == 5 {
                self.write_v5_header(&mut output, first.len(), second.len())?;
            }
        }
        output.append(&mut first);
        output.append(&mut second);
        if !self.blob_lengths.is_empty() {
            output.append(&mut self.blobs);
            output.extend_from_slice(&TRAILER.to_le_bytes());
        }
        Ok(output)
    }
}

fn write_counts(output: &mut Vec<u8>, counts: &[usize]) -> Result<()> {
    for count in counts {
        output.extend_from_slice(&u32::try_from(*count)?.to_le_bytes());
    }
    Ok(())
}

/// Encodes a document with its source version and value types.
///
/// # Errors
/// Returns an error when the document exceeds a format limit.
pub fn encode_kv3(document: &Kv3Document) -> Result<Vec<u8>> {
    document.root.object()?;
    if document.trailing_zero_bytes > 15 || document.version > 5 {
        return Err(Error::new("KV3 version or trailing padding is invalid"));
    }
    let mut encoder = Encoder {
        version: document.version,
        ..Encoder::default()
    };
    encoder.write_value(&document.root, 0, false, false)?;
    let mut output = encoder.finish(document)?;
    output.resize(
        checked_total([output.len(), usize::from(document.trailing_zero_bytes)])?,
        0,
    );
    Ok(output)
}
