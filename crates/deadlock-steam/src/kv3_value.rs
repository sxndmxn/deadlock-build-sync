use deadlock_data::{Error, Result};

/// The optional type flag and extension byte in the source version.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Kv3Flag {
    value: Option<u8>,
    extension: Option<u8>,
}

impl Kv3Flag {
    const EMPTY: Self = Self {
        value: None,
        extension: None,
    };

    pub(super) fn read_type(
        input: &mut crate::binary_reader::BinaryCursor<'_>,
        version: u8,
    ) -> Result<(u8, Self)> {
        let tag = input.read_byte()?;
        let value = (tag & 0x80 != 0).then(|| input.read_byte()).transpose()?;
        let extension = (version >= 3 && tag & 0x40 != 0)
            .then(|| input.read_byte())
            .transpose()?;
        let mask = if version >= 3 { 0x3f } else { 0x7f };
        Ok((tag & mask, Self { value, extension }))
    }

    pub(super) fn write_type(self, bytes: &mut Vec<u8>, tag: u8) {
        let flag = u8::from(self.value.is_some()) << 7;
        let extension = u8::from(self.extension.is_some()) << 6;
        bytes.push(tag | flag | extension);
        bytes.extend(self.value);
        bytes.extend(self.extension);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Kv3Kind {
    Null,
    Boolean(bool),
    Signed(i64),
    Unsigned(u64),
    Float32(u32),
    Float64(u64),
    String(String),
    Blob(Vec<u8>),
    Array(Vec<Kv3Value>),
    Object(Vec<(String, Kv3Value)>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kv3Value {
    pub flag: Kv3Flag,
    pub kind: Kv3Kind,
    pub(super) tag: u8,
    pub(super) element_type: Option<(u8, Kv3Flag)>,
}

impl Kv3Value {
    #[must_use]
    pub const fn new(kind: Kv3Kind) -> Self {
        let tag = match &kind {
            Kv3Kind::Null => 1,
            Kv3Kind::Boolean(true) => 13,
            Kv3Kind::Boolean(false) => 14,
            Kv3Kind::Signed(0) => 15,
            Kv3Kind::Signed(1) => 16,
            Kv3Kind::Signed(_) => 3,
            Kv3Kind::Unsigned(_) => 4,
            Kv3Kind::Float32(_) => 19,
            Kv3Kind::Float64(_) => 5,
            Kv3Kind::String(_) => 6,
            Kv3Kind::Blob(_) => 7,
            Kv3Kind::Array(_) => 8,
            Kv3Kind::Object(_) => 9,
        };
        Self {
            tag,
            element_type: None,
            flag: Kv3Flag::EMPTY,
            kind,
        }
    }

    /// # Errors
    /// Returns an error when the value is not an object.
    pub fn object(&self) -> Result<&[(String, Self)]> {
        match &self.kind {
            Kv3Kind::Object(members) => Ok(members),
            _ => Err(Error::new("KV3 value must be an object")),
        }
    }

    /// # Errors
    /// Returns an error when the value is not an array.
    pub fn array(&self) -> Result<&[Self]> {
        match &self.kind {
            Kv3Kind::Array(values) => Ok(values),
            _ => Err(Error::new("KV3 value must be an array")),
        }
    }

    /// # Errors
    /// Returns an error when the value is not a binary blob.
    pub fn blob(&self) -> Result<&[u8]> {
        match &self.kind {
            Kv3Kind::Blob(bytes) => Ok(bytes),
            _ => Err(Error::new("KV3 value must be a binary blob")),
        }
    }

    /// # Errors
    /// Returns an error when the object or field is missing.
    pub fn field(&self, name: &str) -> Result<&Self> {
        self.object()?
            .iter()
            .find_map(|(key, value)| (key == name).then_some(value))
            .ok_or_else(|| Error::new(format!("KV3 object has no {name} field")))
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kv3Document {
    pub version: u8,
    pub format: [u8; 16],
    pub root: Kv3Value,
    pub trailing_zero_bytes: u8,
}

pub const GENERIC_FORMAT: [u8; 16] = [
    0x7c, 0x16, 0x12, 0x74, 0xe9, 0x06, 0x98, 0x46, 0xaf, 0xf2, 0xe6, 0x3e, 0xb5, 0x90, 0x37, 0xe7,
];
pub const TRAILER: u32 = 0xffee_dd00;

impl Kv3Document {
    #[must_use]
    pub const fn generic(root: Kv3Value) -> Self {
        Self {
            version: 4,
            format: GENERIC_FORMAT,
            root,
            trailing_zero_bytes: 0,
        }
    }
}
