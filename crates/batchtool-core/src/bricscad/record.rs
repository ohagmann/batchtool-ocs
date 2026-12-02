//! Taken over from Open CAD Studio (`src/scene/bricscad_parameters/record.rs`, GPL-3.0, contributed by
//! Oliver Hagmann, 2026-11-24) by way of openCirt: the reading side only.
//!
//! BricsCAD's parameter objects as DWG records (2010 and later), decoded so
//! that encoding them again gives the same bits, and encoded after a change.
//!
//! A record holds the common object header (type, handle, extended data,
//! owner, reactors, extension dictionary) and a body. Most of BricsCAD's
//! classes hold a plain list of named properties; three hold a few values
//! around such a list:
//!
//! - `BDMDBCONSTRAINTMANAGER`: five counts, the objects and child managers it
//!   owns, then its settings;
//! - `BDMOBJECT`: a byte and a count, the object it stands for, its
//!   properties, a count;
//! - `BDMDBOBJECTDEPENDENCY`: its (empty) properties, a count, the object it
//!   depends on.
//!
//! In the data stream a property list is a count and, per property, a type
//! byte and the value. Names and text sit in the string stream and references
//! in the handle stream, both in the order the data stream names them.

use document::{DxfVersion, Handle};

/// A reference through the handle stream and the code it is written with:
/// a reference type (2 to 5) or one of the forms relative to the record's own
/// handle (6, 8, 10, 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ref {
    pub(crate) handle: Handle,
    pub(crate) code: u8,
}

impl Ref {
    pub(crate) fn new(handle: Handle, code: u8) -> Self {
        Self { handle, code }
    }
}

/// A property value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Text(String),
    Integer(i32),
    Real(f64),
    Flag(bool),
    Byte(u8),
    /// Bytes in the data stream; BricsCAD stores some handles this way.
    Raw(Vec<u8>),
    /// A reference: a byte in the data stream, the handle in the handle stream.
    Object {
        kind: u8,
        target: Ref,
    },
    List {
        element: u8,
        items: Vec<Value>,
    },
    Map {
        key: u8,
        value: u8,
        entries: Vec<(Value, Value)>,
    },
}

impl Value {
    pub(crate) fn object(&self) -> Option<Handle> {
        match self {
            Value::Object { target, .. } => Some(target.handle),
            _ => None,
        }
    }
}

/// The named properties of a record, in stored order.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Properties(pub(crate) Vec<(String, Value)>);

impl Properties {
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }
}

/// What a record holds after the common header.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Body {
    Properties(Properties),
    /// `BDMDBCONSTRAINTMANAGER`. `counts[1]` objects and `counts[3]` child
    /// managers, in that order in `children`.
    ConstraintManager {
        counts: [i32; 5],
        children: Vec<Ref>,
        settings: Properties,
    },
    /// `BDMOBJECT`.
    Object {
        lead: u8,
        lead_count: i32,
        entity: Ref,
        properties: Properties,
        tail: i32,
    },
    /// `BDMDBOBJECTDEPENDENCY`.
    Dependency {
        properties: Properties,
        tail: i32,
        entity: Ref,
    },
}

impl Body {}

/// One record of a BricsCAD parameter object.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Record {
    object_type: u16,
    pub(crate) handle: Handle,
    handle_code: u8,
    extended_data: Vec<(Ref, Vec<u8>)>,
    pub(crate) owner: Ref,
    pub(crate) reactors: Vec<Ref>,
    pub(crate) extension_dictionary: Option<Ref>,
    binary_data: bool,
    pub(crate) body: Body,
    pub(crate) version: DxfVersion,
}

impl Record {}

/// Decode the record of a `class` object: the merged data, string and handle
/// streams as the DWG reader keeps them, without the size prefixes and the
/// CRC. `None` for a DWG before 2010 and a record that does not decode in
/// full: any data or string bit left over, or more than padding left in the
/// handle stream.
pub(crate) fn decode(
    class: &str,
    data: &[u8],
    handle_bits: i64,
    version: DxfVersion,
) -> Option<Record> {
    if version < DxfVersion::AC1024 {
        return None;
    }
    let total = data.len().checked_mul(8)?;
    let handles_at = total.checked_sub(usize::try_from(handle_bits).ok()?)?;
    let mut main = Bits::new(data, 0, handles_at);
    let object_type = main.object_type()?;
    let (handle_code, own) = main.handle(0)?;
    let mut extended_data = Vec::new();
    loop {
        let size = main.bit_short()?;
        if size < 0 {
            return None;
        }
        if size == 0 {
            break;
        }
        let (code, application) = main.handle(0)?;
        let bytes = (0..size).map(|_| main.byte()).collect::<Option<Vec<_>>>()?;
        extended_data.push((Ref::new(Handle::from(application), code), bytes));
    }
    let reactor_count = usize::try_from(main.bit_long()?).ok()?;
    if reactor_count > total {
        return None;
    }
    let has_extension_dictionary = !main.bit()?;
    let binary_data = version >= DxfVersion::AC1027 && main.bit()?;

    let (strings_at, strings_end) = string_stream(data, handles_at)?;
    if main.pos > strings_at {
        return None;
    }
    main.end = strings_at;
    let mut handles = Bits::new(data, handles_at, total);
    let reference = |handles: &mut Bits| {
        handles
            .handle(own)
            .map(|(code, handle)| Ref::new(Handle::from(handle), code))
    };
    let owner = reference(&mut handles)?;
    let reactors = (0..reactor_count)
        .map(|_| reference(&mut handles))
        .collect::<Option<Vec<_>>>()?;
    let extension_dictionary = if has_extension_dictionary {
        Some(reference(&mut handles)?)
    } else {
        None
    };
    let mut reader = Reader {
        main,
        strings: Bits::new(data, strings_at, strings_end),
        handles,
        own,
    };
    let body = reader.body(class)?;
    let complete = reader.main.pos == reader.main.end
        && reader.strings.pos == reader.strings.end
        && reader.handles.end - reader.handles.pos < 8;
    complete.then_some(Record {
        object_type,
        handle: Handle::from(own),
        handle_code,
        extended_data,
        owner,
        reactors,
        extension_dictionary,
        binary_data,
        body,
        version,
    })
}

/// The bit range of the string stream, which ends where the data stream's
/// last bit says whether there is one.
fn string_stream(data: &[u8], handles_at: usize) -> Option<(usize, usize)> {
    let flag = handles_at.checked_sub(1)?;
    if !Bits::new(data, flag, handles_at).bit()? {
        return Some((flag, flag));
    }
    let size_at = flag.checked_sub(16)?;
    let mut size = usize::from(Bits::new(data, size_at, flag).raw_short()?);
    let mut start = size_at;
    if size & 0x8000 != 0 {
        let high_at = size_at.checked_sub(16)?;
        let high = usize::from(Bits::new(data, high_at, size_at).raw_short()?);
        size = (size & 0x7FFF) | (high << 15);
        start = high_at;
    }
    Some((start.checked_sub(size)?, start))
}

struct Reader<'a> {
    main: Bits<'a>,
    strings: Bits<'a>,
    handles: Bits<'a>,
    own: u64,
}

impl Reader<'_> {
    fn body(&mut self, class: &str) -> Option<Body> {
        Some(match class {
            "BDMDBCONSTRAINTMANAGER" => {
                let mut counts = [0; 5];
                for count in &mut counts {
                    *count = self.main.bit_long()?;
                }
                // Only the objects and child managers are understood.
                if counts[2] != 0 || counts[4] != 0 {
                    return None;
                }
                let children =
                    usize::try_from(counts[1]).ok()? + usize::try_from(counts[3]).ok()?;
                if children > self.handles.end {
                    return None;
                }
                let children = (0..children)
                    .map(|_| self.reference())
                    .collect::<Option<Vec<_>>>()?;
                Body::ConstraintManager {
                    counts,
                    children,
                    settings: self.properties()?,
                }
            }
            "BDMOBJECT" => Body::Object {
                lead: self.main.byte()?,
                lead_count: self.main.bit_long()?,
                entity: self.reference()?,
                properties: self.properties()?,
                tail: self.main.bit_long()?,
            },
            "BDMDBOBJECTDEPENDENCY" => Body::Dependency {
                properties: self.properties()?,
                tail: self.main.bit_long()?,
                entity: self.reference()?,
            },
            _ => Body::Properties(self.properties()?),
        })
    }

    fn reference(&mut self) -> Option<Ref> {
        let (code, handle) = self.handles.handle(self.own)?;
        Some(Ref::new(Handle::from(handle), code))
    }

    fn properties(&mut self) -> Option<Properties> {
        let count = self.count()?;
        let mut properties = Vec::with_capacity(count.min(64));
        for _ in 0..count {
            let name = self.text()?;
            let kind = self.main.byte()?;
            properties.push((name, self.value(kind, 0)?));
        }
        Some(Properties(properties))
    }

    fn value(&mut self, kind: u8, depth: u8) -> Option<Value> {
        // Lists and maps nest a level or two; a deeper one is not a property
        // list.
        if depth > 4 {
            return None;
        }
        Some(match kind {
            2 => Value::Text(self.text()?),
            3 => Value::Integer(self.main.bit_long()?),
            4 => Value::Real(self.main.bit_double()?),
            5 => Value::Flag(self.main.bit()?),
            6 => Value::Byte(self.main.byte()?),
            7 => {
                let length = self.main.byte()?;
                Value::Raw(
                    (0..length)
                        .map(|_| self.main.byte())
                        .collect::<Option<_>>()?,
                )
            }
            8 => Value::Object {
                kind: self.main.byte()?,
                target: self.reference()?,
            },
            9 => {
                let element = self.main.byte()?;
                let count = self.count()?;
                Value::List {
                    element,
                    items: (0..count)
                        .map(|_| self.value(element, depth + 1))
                        .collect::<Option<_>>()?,
                }
            }
            10 => {
                let key = self.main.byte()?;
                let value = self.main.byte()?;
                let count = self.count()?;
                Value::Map {
                    key,
                    value,
                    entries: (0..count)
                        .map(|_| Some((self.value(key, depth + 1)?, self.value(value, depth + 1)?)))
                        .collect::<Option<_>>()?,
                }
            }
            _ => return None,
        })
    }

    /// An element count. Every element takes at least one bit of one of the
    /// streams, so a count beyond the record's bits is not one.
    fn count(&mut self) -> Option<usize> {
        let count = usize::try_from(self.main.bit_long()?).ok()?;
        (count <= self.main.data.len() * 8).then_some(count)
    }

    /// A string from the string stream: a length, then UTF-16 code units.
    fn text(&mut self) -> Option<String> {
        let length = usize::try_from(self.strings.bit_short()?).ok()?;
        if length * 16 > self.strings.end - self.strings.pos {
            return None;
        }
        let units: Vec<u16> = (0..length)
            .map(|_| self.strings.raw_short())
            .collect::<Option<_>>()?;
        Some(String::from_utf16_lossy(&units))
    }
}

/// A bit range of a record, read most significant bit first.
pub(super) struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], pos: usize, end: usize) -> Self {
        Self {
            data,
            pos,
            end: end.min(data.len() * 8),
        }
    }

    fn bit(&mut self) -> Option<bool> {
        if self.pos >= self.end {
            return None;
        }
        let bit = self.data[self.pos / 8] >> (7 - self.pos % 8) & 1;
        self.pos += 1;
        Some(bit == 1)
    }

    fn bits(&mut self, count: u32) -> Option<u32> {
        (0..count).try_fold(0, |value, _| Some(value << 1 | u32::from(self.bit()?)))
    }

    fn byte(&mut self) -> Option<u8> {
        self.bits(8).map(|value| value as u8)
    }

    fn raw_short(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn raw_long(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([
            self.byte()?,
            self.byte()?,
            self.byte()?,
            self.byte()?,
        ]))
    }

    fn bit_short(&mut self) -> Option<i16> {
        Some(match self.bits(2)? {
            0 => self.raw_short()? as i16,
            1 => i16::from(self.byte()?),
            2 => 0,
            _ => 256,
        })
    }

    fn bit_long(&mut self) -> Option<i32> {
        match self.bits(2)? {
            0 => Some(self.raw_long()? as i32),
            1 => Some(i32::from(self.byte()?)),
            2 => Some(0),
            _ => None,
        }
    }

    fn bit_double(&mut self) -> Option<f64> {
        match self.bits(2)? {
            0 => {
                let mut bytes = [0; 8];
                for byte in &mut bytes {
                    *byte = self.byte()?;
                }
                Some(f64::from_le_bytes(bytes))
            }
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }

    /// The object type of a DWG 2010 or later record.
    fn object_type(&mut self) -> Option<u16> {
        match self.bits(2)? {
            0 => self.byte().map(u16::from),
            1 => self.byte().map(|byte| 0x1F0 + u16::from(byte)),
            _ => self.raw_short(),
        }
    }

    /// A handle reference as its code and the handle; the offset forms count
    /// from `reference`.
    fn handle(&mut self, reference: u64) -> Option<(u8, u64)> {
        let form = self.byte()?;
        let mut value = 0u64;
        for _ in 0..form & 0x0F {
            value = value << 8 | u64::from(self.byte()?);
        }
        let code = form >> 4;
        let handle = match code {
            0x6 => reference.checked_add(1)?,
            0x8 => reference.checked_sub(1)?,
            0xA => reference.checked_add(value)?,
            0xC => reference.checked_sub(value)?,
            _ => value,
        };
        Some((code, handle))
    }
}
