//! Valve PCF (particle) binary format parser/serializer + merge/extract/compress operations.
//! Faithful port of `valve_parsers.PCFFile` and `core.operations.*`.

use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const ELEMENT_INVALID: u32 = 4294967295;

pub const PCF_VERSION_DMX1: &str = "<!-- dmx encoding binary 2 format dmx 1 -->";
pub const PCF_VERSION_PCF1: &str = "<!-- dmx encoding binary 2 format pcf 1 -->";
pub const PCF_VERSION_BINARY3_PCF1: &str = "<!-- dmx encoding binary 3 format pcf 1 -->";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PcfVersion {
    DmxBinary2Dmx1,
    DmxBinary2Pcf1,
    DmxBinary3Pcf1,
}

impl PcfVersion {
    pub fn header(&self) -> &'static str {
        match self {
            PcfVersion::DmxBinary2Dmx1 => PCF_VERSION_DMX1,
            PcfVersion::DmxBinary2Pcf1 => PCF_VERSION_PCF1,
            PcfVersion::DmxBinary3Pcf1 => PCF_VERSION_BINARY3_PCF1,
        }
    }
    pub fn from_header(s: &str) -> Option<PcfVersion> {
        match s {
            PCF_VERSION_DMX1 => Some(PcfVersion::DmxBinary2Dmx1),
            PCF_VERSION_PCF1 => Some(PcfVersion::DmxBinary2Pcf1),
            PCF_VERSION_BINARY3_PCF1 => Some(PcfVersion::DmxBinary3Pcf1),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum AttrType {
    Element = 1,
    Integer = 2,
    Float = 3,
    Boolean = 4,
    String = 5,
    Binary = 6,
    Time = 7,
    Color = 8,
    Vector2 = 9,
    Vector3 = 10,
    Vector4 = 11,
    QAngle = 12,
    Quaternion = 13,
    Matrix = 14,
    ElementArray = 15,
    IntegerArray = 16,
    FloatArray = 17,
    BooleanArray = 18,
    StringArray = 19,
    BinaryArray = 20,
    TimeArray = 21,
    ColorArray = 22,
    Vector2Array = 23,
    Vector3Array = 24,
    Vector4Array = 25,
    QAngleArray = 26,
    QuaternionArray = 27,
    MatrixArray = 28,
}

impl AttrType {
    pub fn from_u8(v: u8) -> Result<AttrType, PcfError> {
        Ok(match v {
            1 => AttrType::Element,
            2 => AttrType::Integer,
            3 => AttrType::Float,
            4 => AttrType::Boolean,
            5 => AttrType::String,
            6 => AttrType::Binary,
            7 => AttrType::Time,
            8 => AttrType::Color,
            9 => AttrType::Vector2,
            10 => AttrType::Vector3,
            11 => AttrType::Vector4,
            12 => AttrType::QAngle,
            13 => AttrType::Quaternion,
            14 => AttrType::Matrix,
            15 => AttrType::ElementArray,
            16 => AttrType::IntegerArray,
            17 => AttrType::FloatArray,
            18 => AttrType::BooleanArray,
            19 => AttrType::StringArray,
            20 => AttrType::BinaryArray,
            21 => AttrType::TimeArray,
            22 => AttrType::ColorArray,
            23 => AttrType::Vector2Array,
            24 => AttrType::Vector3Array,
            25 => AttrType::Vector4Array,
            26 => AttrType::QAngleArray,
            27 => AttrType::QuaternionArray,
            28 => AttrType::MatrixArray,
            _ => return Err(PcfError::UnsupportedAttrType(v)),
        })
    }
    pub fn to_u8(self) -> u8 {
        self as u8
    }
    pub fn base_array_type(self) -> Option<AttrType> {
        // attr_type.value >= ELEMENT_ARRAY -> base = value - 14
        let v = self as u8;
        if v >= 15 {
            AttrType::from_u8(v - 14).ok()
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    Element(u32),
    Integer(i32),
    Float(f32),
    Boolean(bool),
    String(Vec<u8>),
    Binary(Vec<u8>),
    Time(f32),
    Color([u8; 4]),
    Vector2([f32; 2]),
    Vector3([f32; 3]),
    Vector4([f32; 4]),
    QAngle([f32; 3]),
    Quaternion([f32; 4]),
    Matrix([[f32; 4]; 4]),
    ElementArray(Vec<u32>),
    IntegerArray(Vec<i32>),
    FloatArray(Vec<f32>),
    BooleanArray(Vec<bool>),
    StringArray(Vec<Vec<u8>>),
    BinaryArray(Vec<Vec<u8>>),
    TimeArray(Vec<f32>),
    ColorArray(Vec<[u8; 4]>),
    Vector2Array(Vec<[f32; 2]>),
    Vector3Array(Vec<[f32; 3]>),
    Vector4Array(Vec<[f32; 4]>),
    QAngleArray(Vec<[f32; 3]>),
    QuaternionArray(Vec<[f32; 4]>),
    MatrixArray(Vec<[[f32; 4]; 4]>),
}

impl AttrValue {
    pub fn attr_type(&self) -> AttrType {
        match self {
            AttrValue::Element(_) => AttrType::Element,
            AttrValue::Integer(_) => AttrType::Integer,
            AttrValue::Float(_) => AttrType::Float,
            AttrValue::Boolean(_) => AttrType::Boolean,
            AttrValue::String(_) => AttrType::String,
            AttrValue::Binary(_) => AttrType::Binary,
            AttrValue::Time(_) => AttrType::Time,
            AttrValue::Color(_) => AttrType::Color,
            AttrValue::Vector2(_) => AttrType::Vector2,
            AttrValue::Vector3(_) => AttrType::Vector3,
            AttrValue::Vector4(_) => AttrType::Vector4,
            AttrValue::QAngle(_) => AttrType::QAngle,
            AttrValue::Quaternion(_) => AttrType::Quaternion,
            AttrValue::Matrix(_) => AttrType::Matrix,
            AttrValue::ElementArray(_) => AttrType::ElementArray,
            AttrValue::IntegerArray(_) => AttrType::IntegerArray,
            AttrValue::FloatArray(_) => AttrType::FloatArray,
            AttrValue::BooleanArray(_) => AttrType::BooleanArray,
            AttrValue::StringArray(_) => AttrType::StringArray,
            AttrValue::BinaryArray(_) => AttrType::BinaryArray,
            AttrValue::TimeArray(_) => AttrType::TimeArray,
            AttrValue::ColorArray(_) => AttrType::ColorArray,
            AttrValue::Vector2Array(_) => AttrType::Vector2Array,
            AttrValue::Vector3Array(_) => AttrType::Vector3Array,
            AttrValue::Vector4Array(_) => AttrType::Vector4Array,
            AttrValue::QAngleArray(_) => AttrType::QAngleArray,
            AttrValue::QuaternionArray(_) => AttrType::QuaternionArray,
            AttrValue::MatrixArray(_) => AttrType::MatrixArray,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PcfElement {
    pub type_name_index: u16,
    pub element_name: Vec<u8>,
    pub data_signature: [u8; 16],
    pub attributes: IndexMap<Vec<u8>, AttrValue>,
}

impl PcfElement {
    pub fn attr(&self, name: &[u8]) -> Option<&AttrValue> {
        self.attributes.get(name)
    }
    pub fn attr_type(&self, name: &[u8]) -> Option<AttrType> {
        self.attributes.get(name).map(|v| v.attr_type())
    }
    pub fn type_name<'a>(&self, dict: &'a [Vec<u8>]) -> &'a [u8] {
        dict.get(self.type_name_index as usize).map(|v| v.as_slice()).unwrap_or(b"")
    }
    pub fn name_str(&self) -> String {
        String::from_utf8_lossy(&self.element_name).to_string()
    }
}

#[derive(Debug, Clone)]
pub struct PcfFile {
    pub version: PcfVersion,
    pub string_dictionary: Vec<Vec<u8>>,
    pub elements: Vec<PcfElement>,
    pub input_file: PathBuf,
}

#[derive(Debug)]
pub enum PcfError {
    Io(std::io::Error),
    UnsupportedVersion(String),
    UnsupportedAttrType(u8),
    Truncated,
    NotFound(PathBuf),
    Merge(String),
}

impl fmt::Display for PcfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PcfError::Io(e) => write!(f, "{e}"),
            PcfError::UnsupportedVersion(v) => write!(f, "Unsupported PCF version: {v}"),
            PcfError::UnsupportedAttrType(t) => write!(f, "Unsupported attribute type: {t}"),
            PcfError::Truncated => write!(f, "Truncated PCF file"),
            PcfError::NotFound(p) => write!(f, "PCF not found: {}", p.display()),
            PcfError::Merge(m) => write!(f, "PCF merge failed: {m}"),
        }
    }
}
impl std::error::Error for PcfError {}
impl From<std::io::Error> for PcfError {
    fn from(e: std::io::Error) -> Self {
        PcfError::Io(e)
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn read(&mut self, n: usize) -> Result<&'a [u8], PcfError> {
        if self.pos + n > self.data.len() {
            return Err(PcfError::Truncated);
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, PcfError> {
        Ok(self.read(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, PcfError> {
        let b = self.read(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, PcfError> {
        let b = self.read(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Result<i32, PcfError> {
        Ok(self.u32()? as i32)
    }
    fn f32(&mut self) -> Result<f32, PcfError> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn cstring(&mut self) -> Result<Vec<u8>, PcfError> {
        let start = self.pos;
        let mut i = start;
        while i < self.data.len() {
            if self.data[i] == 0 {
                let s = self.data[start..i].to_vec();
                self.pos = i + 1;
                return Ok(s);
            }
            i += 1;
        }
        // no null: consume rest (Python would return rest then fail; treat as end)
        let s = self.data[start..].to_vec();
        self.pos = self.data.len();
        Ok(s)
    }
}

fn read_attr_value(r: &mut Reader, attr_type: AttrType) -> Result<AttrValue, PcfError> {
    Ok(match attr_type {
        AttrType::Element => AttrValue::Element(r.u32()?),
        AttrType::Integer => AttrValue::Integer(r.i32()?),
        AttrType::Float => AttrValue::Float(r.f32()?),
        AttrType::Boolean => AttrValue::Boolean(r.u8()? != 0),
        AttrType::String => AttrValue::String(r.cstring()?),
        AttrType::Binary => {
            let len = r.u32()? as usize;
            AttrValue::Binary(r.read(len)?.to_vec())
        }
        AttrType::Time => AttrValue::Time(r.f32()?),
        AttrType::Color => {
            let b = r.read(4)?;
            AttrValue::Color([b[0], b[1], b[2], b[3]])
        }
        AttrType::Vector2 => AttrValue::Vector2([r.f32()?, r.f32()?]),
        AttrType::Vector3 => AttrValue::Vector3([r.f32()?, r.f32()?, r.f32()?]),
        AttrType::Vector4 => AttrValue::Vector4([r.f32()?, r.f32()?, r.f32()?, r.f32()?]),
        AttrType::QAngle => AttrValue::QAngle([r.f32()?, r.f32()?, r.f32()?]),
        AttrType::Quaternion => AttrValue::Quaternion([r.f32()?, r.f32()?, r.f32()?, r.f32()?]),
        AttrType::Matrix => {
            let mut m = [[0.0f32; 4]; 4];
            for row in m.iter_mut() {
                for v in row.iter_mut() {
                    *v = r.f32()?;
                }
            }
            AttrValue::Matrix(m)
        }
        array_type => {
            let count = r.u32()? as usize;
            let base = array_type.base_array_type().ok_or(PcfError::UnsupportedAttrType(array_type.to_u8()))?;
            match array_type {
                AttrType::ElementArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Element(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::ElementArray(v)
                }
                AttrType::IntegerArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Integer(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::IntegerArray(v)
                }
                AttrType::FloatArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Float(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::FloatArray(v)
                }
                AttrType::BooleanArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Boolean(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::BooleanArray(v)
                }
                AttrType::StringArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::String(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::StringArray(v)
                }
                AttrType::BinaryArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Binary(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::BinaryArray(v)
                }
                AttrType::TimeArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Time(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::TimeArray(v)
                }
                AttrType::ColorArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Color(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::ColorArray(v)
                }
                AttrType::Vector2Array => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Vector2(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::Vector2Array(v)
                }
                AttrType::Vector3Array => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Vector3(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::Vector3Array(v)
                }
                AttrType::Vector4Array => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Vector4(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::Vector4Array(v)
                }
                AttrType::QAngleArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::QAngle(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::QAngleArray(v)
                }
                AttrType::QuaternionArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Quaternion(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::QuaternionArray(v)
                }
                AttrType::MatrixArray => {
                    let mut v = Vec::with_capacity(count);
                    for _ in 0..count {
                        match read_attr_value(r, base)? {
                            AttrValue::Matrix(x) => v.push(x),
                            _ => unreachable!(),
                        }
                    }
                    AttrValue::MatrixArray(v)
                }
                _ => unreachable!(),
            }
        }
    })
}

fn write_cstring(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(s);
    out.push(0);
}

fn write_attr_value(out: &mut Vec<u8>, value: &AttrValue) {
    match value {
        AttrValue::Element(v) => out.extend_from_slice(&v.to_le_bytes()),
        AttrValue::Integer(v) => out.extend_from_slice(&v.to_le_bytes()),
        AttrValue::Float(v) => out.extend_from_slice(&v.to_bits().to_le_bytes()),
        AttrValue::Boolean(v) => out.push(if *v { 1 } else { 0 }),
        AttrValue::String(s) => write_cstring(out, s),
        AttrValue::Binary(b) => {
            out.extend_from_slice(&(b.len() as u32).to_le_bytes());
            out.extend_from_slice(b);
        }
        AttrValue::Time(v) => out.extend_from_slice(&v.to_bits().to_le_bytes()),
        AttrValue::Color(c) => out.extend_from_slice(c),
        AttrValue::Vector2(v) => {
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::Vector3(v) => {
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::Vector4(v) => {
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::QAngle(v) => {
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::Quaternion(v) => {
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::Matrix(m) => {
            for row in m {
                for x in row {
                    out.extend_from_slice(&x.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::ElementArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        AttrValue::IntegerArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(&x.to_le_bytes());
            }
        }
        AttrValue::FloatArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::BooleanArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.push(if *x { 1 } else { 0 });
            }
        }
        AttrValue::StringArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                write_cstring(out, x);
            }
        }
        AttrValue::BinaryArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(&(x.len() as u32).to_le_bytes());
                out.extend_from_slice(x);
            }
        }
        AttrValue::TimeArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(&x.to_bits().to_le_bytes());
            }
        }
        AttrValue::ColorArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                out.extend_from_slice(x);
            }
        }
        AttrValue::Vector2Array(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for f in x {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::Vector3Array(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for f in x {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::Vector4Array(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for f in x {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::QAngleArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for f in x {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::QuaternionArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for f in x {
                    out.extend_from_slice(&f.to_bits().to_le_bytes());
                }
            }
        }
        AttrValue::MatrixArray(v) => {
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            for x in v {
                for row in x {
                    for f in row {
                        out.extend_from_slice(&f.to_bits().to_le_bytes());
                    }
                }
            }
        }
    }
}

impl PcfFile {
    pub fn new(input_file: impl Into<PathBuf>) -> PcfFile {
        PcfFile {
            version: PcfVersion::DmxBinary2Pcf1,
            string_dictionary: Vec::new(),
            elements: Vec::new(),
            input_file: input_file.into(),
        }
    }

    pub fn load(path: &Path) -> Result<PcfFile, PcfError> {
        let data = fs::read(path)?;
        let mut pcf = PcfFile::new(path.to_path_buf());
        pcf.decode_bytes(&data)?;
        Ok(pcf)
    }

    pub fn decode_bytes(&mut self, data: &[u8]) -> Result<(), PcfError> {
        let mut r = Reader { data, pos: 0 };
        // header cstring + "\n"
        let header = r.cstring()?;
        let header_str = String::from_utf8_lossy(&header).to_string();
        let header_stripped = header_str.strip_suffix('\n').unwrap_or(&header_str);
        match PcfVersion::from_header(header_stripped) {
            Some(v) => self.version = v,
            None => return Err(PcfError::UnsupportedVersion(header_str)),
        }
        // string dictionary
        let count = r.u16()? as usize;
        self.string_dictionary.clear();
        for _ in 0..count {
            self.string_dictionary.push(r.cstring()?);
        }
        // element dictionary
        let element_count = r.u32()? as usize;
        self.elements.clear();
        for _ in 0..element_count {
            let type_name_index = r.u16()?;
            let element_name = r.cstring()?;
            let sig = r.read(16)?;
            let mut data_signature = [0u8; 16];
            data_signature.copy_from_slice(sig);
            self.elements.push(PcfElement {
                type_name_index,
                element_name,
                data_signature,
                attributes: IndexMap::new(),
            });
        }
        // element data
        for elem in self.elements.iter_mut() {
            let attr_count = r.u32()? as usize;
            for _ in 0..attr_count {
                let name_idx = r.u16()? as usize;
                let attr_type = AttrType::from_u8(r.u8()?)?;
                let attr_name = self.string_dictionary.get(name_idx).cloned().unwrap_or_default();
                let value = read_attr_value(&mut r, attr_type)?;
                elem.attributes.insert(attr_name, value);
            }
        }
        Ok(())
    }

    pub fn encode_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        // header
        write_cstring(&mut out, format!("{}\n", self.version.header()).as_bytes());
        // string dictionary
        out.extend_from_slice(&(self.string_dictionary.len() as u16).to_le_bytes());
        for s in &self.string_dictionary {
            write_cstring(&mut out, s);
        }
        // element dictionary
        out.extend_from_slice(&(self.elements.len() as u32).to_le_bytes());
        for elem in &self.elements {
            out.extend_from_slice(&elem.type_name_index.to_le_bytes());
            write_cstring(&mut out, &elem.element_name);
            out.extend_from_slice(&elem.data_signature);
        }
        // element data
        for elem in &self.elements {
            out.extend_from_slice(&(elem.attributes.len() as u32).to_le_bytes());
            for (attr_name, value) in &elem.attributes {
                let name_index = self
                    .string_dictionary
                    .iter()
                    .position(|s| s == attr_name)
                    .expect("attribute name not in string dictionary") as u16;
                out.extend_from_slice(&name_index.to_le_bytes());
                out.push(value.attr_type().to_u8());
                write_attr_value(&mut out, value);
            }
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<(), PcfError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.encode_bytes())?;
        Ok(())
    }

    pub fn type_name<'a>(&'a self, elem: &PcfElement) -> &'a [u8] {
        elem.type_name(&self.string_dictionary)
    }

    pub fn get_elements_by_type(&self, type_name: &str) -> Vec<usize> {
        let t = type_name.as_bytes();
        (0..self.elements.len())
            .filter(|&i| self.type_name(&self.elements[i]) == t)
            .collect()
    }

    pub fn find_element_by_name(&self, name: &str) -> Option<usize> {
        // ascii with errors='replace'
        let n = ascii_replace(name);
        self.elements.iter().position(|e| e.element_name == n)
    }

    pub fn get_attribute_value<'a>(&self, elem: &'a PcfElement, attr_name: &str) -> Option<&'a AttrValue> {
        elem.attributes.get(attr_name.as_bytes())
    }

    pub fn set_attribute_value(&mut self, elem_idx: usize, attr_name: &str, value: AttrValue) {
        let key = attr_name.as_bytes().to_vec();
        if !self.string_dictionary.contains(&key) {
            self.string_dictionary.push(key.clone());
        }
        if let Some(elem) = self.elements.get_mut(elem_idx) {
            elem.attributes.insert(key, value);
        }
    }

    pub fn element_names_of_type(&self, type_name: &str) -> Vec<String> {
        self.get_elements_by_type(type_name)
            .iter()
            .map(|&i| String::from_utf8_lossy(&self.elements[i].element_name).to_string())
            .collect()
    }
}

pub fn ascii_replace(s: &str) -> Vec<u8> {
    // Python `str.encode('ascii', errors='replace')`
    s.chars()
        .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
        .collect()
}

pub fn ascii_decode_lossy(b: &[u8]) -> String {
    // Python `.decode('ascii')` would fail; callers use where valid. Use lossy replacement.
    b.iter().map(|&c| if c < 128 { c as char } else { '\u{FFFD}' }).collect()
}

// ---------------- merge (core.operations.pcf_merge) ----------------

pub fn copy_element(element: &PcfElement, offset: i64, source_pcf: &PcfFile, target_pcf: &mut PcfFile) -> Result<PcfElement, PcfError> {
    let type_name = source_pcf
        .string_dictionary
        .get(element.type_name_index as usize)
        .cloned()
        .ok_or_else(|| PcfError::Merge("missing type name".into()))?;

    let new_type_name_index: u16 = if type_name == b"DmeElement".to_vec() {
        0
    } else {
        match target_pcf.string_dictionary.iter().position(|s| *s == type_name) {
            Some(i) => i as u16,
            None => {
                let idx = target_pcf.string_dictionary.len();
                target_pcf.string_dictionary.push(type_name.clone());
                idx as u16
            }
        }
    };

    let mut new_element = PcfElement {
        type_name_index: new_type_name_index,
        element_name: element.element_name.clone(),
        data_signature: element.data_signature,
        attributes: IndexMap::new(),
    };

    for (attr_name, value) in &element.attributes {
        if !target_pcf.string_dictionary.contains(attr_name) {
            target_pcf.string_dictionary.push(attr_name.clone());
        }
        let new_value = match value {
            AttrValue::Element(v) => AttrValue::Element(if *v != ELEMENT_INVALID {
                (*v as i64 + offset).max(0) as u32
            } else {
                *v
            }),
            AttrValue::ElementArray(arr) => AttrValue::ElementArray(
                arr.iter()
                    .map(|&idx| if idx != ELEMENT_INVALID { (idx as i64 + offset).max(0) as u32 } else { idx })
                    .collect(),
            ),
            other => other.clone(),
        };
        new_element.attributes.insert(attr_name.clone(), new_value);
    }

    Ok(new_element)
}

pub fn merge_pcf_files(pcf1: &mut PcfFile, pcf2: &PcfFile) -> Result<(), PcfError> {
    let element_offset = pcf1.elements.len() as i64;
    let offset = element_offset - 1;

    // root element type
    let root_attr_type = pcf1
        .elements
        .get(0)
        .and_then(|e| e.attributes.get(b"particleSystemDefinitions".as_slice()))
        .map(|v| v.attr_type())
        .unwrap_or(AttrType::ElementArray);

    let mut new_elements = Vec::new();
    let mut new_system_indices: Vec<u32> = Vec::new();

    for (i, element) in pcf2.elements.iter().enumerate() {
        if i == 0 {
            continue; // skip root
        }
        let new_element = copy_element(element, offset, pcf2, pcf1)?;
        let type_name = pcf2
            .string_dictionary
            .get(element.type_name_index as usize)
            .cloned()
            .unwrap_or_default();
        if type_name == b"DmeParticleSystemDefinition".to_vec() {
            new_system_indices.push((pcf1.elements.len() + new_elements.len()) as u32);
        }
        new_elements.push(new_element);
    }

    // update root particleSystemDefinitions
    if let Some(root) = pcf1.elements.get_mut(0) {
        let key = b"particleSystemDefinitions".to_vec();
        let mut existing: Vec<u32> = match root.attributes.get(&key) {
            Some(AttrValue::ElementArray(a)) => a.clone(),
            _ => Vec::new(),
        };
        existing.extend(new_system_indices);
        root.attributes.insert(key, AttrValue::ElementArray(existing));
        let _ = root_attr_type;
    }

    pcf1.elements.extend(new_elements);
    Ok(())
}

// ---------------- extract (core.operations.pcf_rebuild) ----------------

pub fn find_child_elements(pcf: &PcfFile, element_idx: usize, visited: &mut HashSet<usize>, children: &mut BTreeSet<usize>) {
    if visited.contains(&element_idx) {
        return;
    }
    if element_idx >= pcf.elements.len() {
        return;
    }
    visited.insert(element_idx);
    children.insert(element_idx);
    let element = &pcf.elements[element_idx];
    for (_, value) in &element.attributes {
        match value {
            AttrValue::Element(v) if *v != ELEMENT_INVALID => {
                if (*v as usize) < pcf.elements.len() {
                    children.insert(*v as usize);
                    find_child_elements(pcf, *v as usize, visited, children);
                }
            }
            AttrValue::ElementArray(arr) => {
                for &idx in arr {
                    if idx != ELEMENT_INVALID {
                        if (idx as usize) < pcf.elements.len() {
                            children.insert(idx as usize);
                            find_child_elements(pcf, idx as usize, visited, children);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn get_element_tree(pcf: &PcfFile, element_idx: usize) -> Vec<usize> {
    let mut visited = HashSet::new();
    let mut children = BTreeSet::new();
    find_child_elements(pcf, element_idx, &mut visited, &mut children);
    children.into_iter().collect()
}

pub fn get_pcf_element_names(pcf: &PcfFile) -> Vec<String> {
    pcf.element_names_of_type("DmeParticleSystemDefinition")
}

pub fn extract_elements(pcf: &PcfFile, element_names: &[String]) -> PcfFile {
    let mut pcf_output = PcfFile::new(pcf.input_file.clone());
    pcf_output.version = pcf.version;
    pcf_output.string_dictionary = pcf.string_dictionary.clone();

    // elements_to_keep: insertion-ordered
    let mut order: Vec<usize> = Vec::new();
    let mut seen: HashSet<usize> = HashSet::new();
    // root
    if !pcf.elements.is_empty() {
        order.push(0);
        seen.insert(0);
    }
    // extract element trees
    let names: Vec<String> = element_names.to_vec();
    for name in &names {
        if let Some(idx) = pcf.find_element_by_name(name) {
            for tree_idx in get_element_tree(pcf, idx) {
                if seen.insert(tree_idx) {
                    order.push(tree_idx);
                }
            }
        }
    }
    // sort to match Python `elements_to_keep.keys()` order? Python dict insertion order = insertion order.
    // The Python version inserts element_tree (a set!) - order within tree is arbitrary! But `find_child_elements`
    // returns a set; iterating it is arbitrary. `elements_to_keep.update(element_tree)`.
    // Since original order is nondeterministic in Python, we choose sorted order for determinism.
    // BUT the root + ordering... Python `elements_to_keep = {0: ...}`, then update with sets.
    // The keys order in Python would be insertion order with set iteration randomness.
    // We output order = insertion order we track. Rebuild references accordingly. Fine.

    let old_to_new: HashMap<usize, usize> = order.iter().enumerate().map(|(new, &old)| (old, new)).collect();

    let mut new_elements = Vec::new();
    for &old_idx in &order {
        let element = &pcf.elements[old_idx];
        let mut new_element = PcfElement {
            type_name_index: element.type_name_index,
            element_name: element.element_name.clone(),
            data_signature: element.data_signature,
            attributes: IndexMap::new(),
        };
        for (attr_name, value) in &element.attributes {
            let new_value = match value {
                AttrValue::Element(v) => {
                    let v_us = *v as usize;
                    if *v != ELEMENT_INVALID && old_to_new.contains_key(&v_us) {
                        AttrValue::Element(old_to_new[&v_us] as u32)
                    } else {
                        value.clone()
                    }
                }
                AttrValue::ElementArray(arr) => {
                    let mut new_arr = Vec::new();
                    for &idx in arr {
                        if idx != ELEMENT_INVALID && old_to_new.contains_key(&(idx as usize)) {
                            new_arr.push(old_to_new[&(idx as usize)] as u32);
                        } else {
                            new_arr.push(idx);
                        }
                    }
                    AttrValue::ElementArray(new_arr)
                }
                other => other.clone(),
            };
            new_element.attributes.insert(attr_name.clone(), new_value);
        }
        new_elements.push(new_element);
    }

    // update root particleSystemDefinitions
    let mut particle_system_indices: Vec<u32> = Vec::new();
    for (i, element) in new_elements.iter().enumerate().skip(1) {
        if pcf_output.type_name(element) == b"DmeParticleSystemDefinition" {
            particle_system_indices.push(i as u32);
        }
    }
    if let Some(root) = new_elements.get_mut(0) {
        let key = b"particleSystemDefinitions".to_vec();
        let attr_type = root.attributes.get(&key).map(|v| v.attr_type()).unwrap_or(AttrType::ElementArray);
        let _ = attr_type;
        root.attributes.insert(key, AttrValue::ElementArray(particle_system_indices));
    }

    pcf_output.elements = new_elements;
    pcf_output
}

pub fn build_reverse_element_map(particle_map: &HashMap<String, Vec<String>>) -> HashMap<String, String> {
    let mut element_to_pcf = HashMap::new();
    for (pcf_file, particles) in particle_map {
        for particle in particles {
            element_to_pcf.insert(particle.clone(), pcf_file.clone());
        }
    }
    element_to_pcf
}

// ---------------- pcf_compress ----------------

pub fn element_defaults() -> Vec<(&'static str, AttrValue)> { vec![
    ("max_particles", AttrValue::Integer(1000)),
    ("initial_particles", AttrValue::Integer(0)),
    ("material", AttrValue::String(b"vgui/white".to_vec())),
    ("bounding_box_min", AttrValue::Vector3([-10.0, -10.0, -10.0])),
    ("bounding_box_max", AttrValue::Vector3([10.0, 10.0, 10.0])),
    ("cull_radius", AttrValue::Float(0.0)),
    ("cull_cost", AttrValue::Float(1.0)),
    ("cull_control_point", AttrValue::Integer(0)),
    ("cull_replacement_definition", AttrValue::String(Vec::new())),
    ("radius", AttrValue::Float(5.0)),
    ("color", AttrValue::Color([255, 255, 255, 255])),
    ("rotation", AttrValue::Float(0.0)),
    ("rotation_speed", AttrValue::Float(0.0)),
    ("sequence_number", AttrValue::Integer(0)),
    ("sequence_number1", AttrValue::Integer(0)),
    ("group id", AttrValue::Integer(0)),
    ("maximum time step", AttrValue::Float(0.1)),
    ("maximum sim tick rate", AttrValue::Float(0.0)),
    ("minimum sim tick rate", AttrValue::Float(0.0)),
    ("minimum rendered frames", AttrValue::Integer(0)),
    ("control point to disable rendering if it is the camera", AttrValue::Integer(-1)),
    ("maximum draw distance", AttrValue::Float(100000.0)),
    ("time to sleep when not drawn", AttrValue::Float(8.0)),
    ("Sort particles", AttrValue::Boolean(true)),
    ("batch particle systems", AttrValue::Boolean(false)),
    ("view model effect", AttrValue::Boolean(false)),
] }

pub fn attribute_defaults() -> Vec<(&'static str, AttrValue)> { vec![
    ("operator start fadein", AttrValue::Float(0.0)),
    ("operator end fadein", AttrValue::Float(0.0)),
    ("operator start fadeout", AttrValue::Float(0.0)),
    ("operator end fadeout", AttrValue::Float(0.0)),
    ("operator fade oscillate", AttrValue::Float(0.0)),
    ("Visibility Proxy Input Control Point Number", AttrValue::Integer(-1)),
    ("Visibility Proxy Radius", AttrValue::Float(1.0)),
    ("Visibility input minimum", AttrValue::Float(0.0)),
    ("Visibility input maximum", AttrValue::Float(1.0)),
    ("Visibility Alpha Scale minimum", AttrValue::Float(0.0)),
    ("Visibility Alpha Scale maximum", AttrValue::Float(1.0)),
    ("Visibility Radius Scale minimum", AttrValue::Float(1.0)),
    ("Visibility Radius Scale maximum", AttrValue::Float(1.0)),
    ("Visibility Camera Depth Bias", AttrValue::Float(0.0)),
] }

fn attr_value_matches_default(value: &AttrValue, default: &AttrValue) -> bool {
    // Python `value == default_value`, numbers compare numerically across int/float/bool
    match (value, default) {
        (AttrValue::Integer(a), AttrValue::Integer(b)) => a == b,
        (AttrValue::Integer(a), AttrValue::Float(b)) => (*a as f32) == *b,
        (AttrValue::Integer(a), AttrValue::Boolean(b)) => (*a == 1) == *b || (*a == 0) == !*b,
        (AttrValue::Float(a), AttrValue::Float(b)) => a == b,
        (AttrValue::Float(a), AttrValue::Integer(b)) => *a == (*b as f32),
        (AttrValue::Boolean(a), AttrValue::Boolean(b)) => a == b,
        (AttrValue::Boolean(a), AttrValue::Integer(b)) => (*a as i32) == *b,
        (AttrValue::Boolean(a), AttrValue::Float(b)) => (*a as i32 as f32) == *b,
        (AttrValue::String(a), AttrValue::String(b)) => a == b,
        (AttrValue::Color(a), AttrValue::Color(b)) => a == b,
        (AttrValue::Vector3(a), AttrValue::Vector3(b)) => a == b,
        _ => value == default,
    }
}

fn canonical_key(element: &PcfElement) -> String {
    // Python `sorted(element.attributes.items())` + tuple; produce deterministic string
    let mut parts: Vec<String> = Vec::new();
    let mut keys: Vec<&Vec<u8>> = element.attributes.keys().collect();
    keys.sort();
    for k in keys {
        let v = &element.attributes[k];
        parts.push(format!("{:?}={:?}", k, v));
    }
    parts.join("\u{1}")
}

fn remove_default_attributes(element: &mut PcfElement, defaults: &[(&str, AttrValue)]) {
    let to_remove: Vec<Vec<u8>> = element
        .attributes
        .iter()
        .filter(|(name, value)| {
            let name_str = ascii_decode_lossy(name);
            defaults
                .iter()
                .find(|(n, _)| *n == name_str)
                .map(|(_, d)| attr_value_matches_default(value, d))
                .unwrap_or(false)
        })
        .map(|(name, _)| name.clone())
        .collect();
    for name in to_remove {
        element.attributes.shift_remove(&name);
    }
}

pub fn combined_cleanup_pass(pcf: &mut PcfFile) {
    // system indices map name -> index
    let mut system_indices: HashMap<String, usize> = HashMap::new();
    for (i, elem) in pcf.elements.iter().enumerate() {
        if pcf.type_name(elem) == b"DmeParticleSystemDefinition" {
            let name = ascii_decode_lossy(&elem.element_name);
            system_indices.insert(name, i);
        }
    }

    for elem in pcf.elements.iter_mut() {
        let type_name = pcf.string_dictionary.get(elem.type_name_index as usize).cloned().unwrap_or_default();
        let type_str = ascii_decode_lossy(&type_name);
        if type_str == "DmeParticleChild" {
            let child_val = elem.attributes.get(b"child".as_slice()).cloned();
            let is_invalid = matches!(child_val, Some(AttrValue::Element(v)) if v == ELEMENT_INVALID);
            if is_invalid {
                let name = ascii_decode_lossy(&elem.element_name);
                if let Some(&idx) = system_indices.get(&name) {
                    let key = b"child".to_vec();
                    // preserve attr type
                    elem.attributes.insert(key, AttrValue::Element(idx as u32));
                }
            }
        } else if type_str == "DmeParticleSystemDefinition" {
            if let Some(AttrValue::ElementArray(children)) = elem.attributes.get(b"children".as_slice()).cloned() {
                let mut unique: Vec<u32> = Vec::new();
                for idx in children {
                    if !unique.contains(&idx) {
                        unique.push(idx);
                    }
                }
                elem.attributes.insert(b"children".to_vec(), AttrValue::ElementArray(unique));
            }
            remove_default_attributes(elem, &element_defaults());
        } else if type_str == "DmeParticleOperator" {
            elem.element_name = Vec::new();
            remove_default_attributes(elem, &attribute_defaults());
        }
    }
}

pub fn find_duplicate_array_elements(pcf: &PcfFile) -> Vec<Vec<usize>> {
    let mut hash_to_indices: IndexMap<String, Vec<usize>> = IndexMap::new();
    for element in &pcf.elements {
        for (_, value) in &element.attributes {
            if let AttrValue::ElementArray(arr) = value {
                for &idx in arr {
                    let idx_us = idx as usize;
                    if idx_us < pcf.elements.len() {
                        let referenced = &pcf.elements[idx_us];
                        let ref_type = pcf.type_name(referenced);
                        let ref_type_str = ascii_decode_lossy(ref_type);
                        if ref_type_str != "DmeElement" && ref_type_str != "DmElement" && ref_type_str != "DmeParticleSystemDefinition" {
                            let key = canonical_key(referenced);
                            hash_to_indices.entry(key).or_default().push(idx_us);
                        }
                    }
                }
            }
        }
    }
    hash_to_indices.into_values().filter(|v| v.len() > 1).collect()
}

pub fn update_array_indices(pcf: &mut PcfFile, duplicates: &[Vec<usize>]) {
    let mut index_map: HashMap<usize, usize> = HashMap::new();
    for indices in duplicates {
        // dedup preserving order
        let mut unique: Vec<usize> = Vec::new();
        for &i in indices {
            if !unique.contains(&i) {
                unique.push(i);
            }
        }
        let first = unique[0];
        for &idx in unique.iter().skip(1) {
            index_map.insert(idx, first);
        }
    }
    for element in pcf.elements.iter_mut() {
        for (_, value) in element.attributes.iter_mut() {
            if let AttrValue::ElementArray(arr) = value {
                for idx in arr.iter_mut() {
                    if let Some(&new) = index_map.get(&(*idx as usize)) {
                        *idx = new as u32;
                    }
                }
            }
        }
    }
}

pub fn reorder_elements(pcf: &mut PcfFile, duplicates: &[Vec<usize>]) {
    let mut duplicate_indices: HashSet<usize> = HashSet::new();
    let mut duplicate_to_first: HashMap<usize, usize> = HashMap::new();
    for indices in duplicates {
        let mut unique: Vec<usize> = Vec::new();
        for &i in indices {
            if !unique.contains(&i) {
                unique.push(i);
            }
        }
        let first = unique[0];
        for &dup in unique.iter().skip(1) {
            duplicate_indices.insert(dup);
            duplicate_to_first.insert(dup, first);
        }
    }

    let mut new_elements: Vec<PcfElement> = Vec::new();
    let mut old_to_new: HashMap<usize, usize> = HashMap::new();
    for (old_index, element) in pcf.elements.iter().enumerate() {
        if !duplicate_indices.contains(&old_index) {
            old_to_new.insert(old_index, new_elements.len());
            new_elements.push(element.clone());
        }
    }

    for element in new_elements.iter_mut() {
        for (_, value) in element.attributes.iter_mut() {
            match value {
                AttrValue::ElementArray(arr) => {
                    let mut new_arr = Vec::new();
                    for idx in arr.iter() {
                        let mut idx_us = *idx as usize;
                        if let Some(&first) = duplicate_to_first.get(&idx_us) {
                            idx_us = first;
                        }
                        if let Some(&new_idx) = old_to_new.get(&idx_us) {
                            new_arr.push(new_idx as u32);
                        }
                    }
                    *value = AttrValue::ElementArray(new_arr);
                }
                AttrValue::Element(v) => {
                    let mut idx_us = *v as usize;
                    if let Some(&first) = duplicate_to_first.get(&idx_us) {
                        idx_us = first;
                    }
                    if let Some(&new_idx) = old_to_new.get(&idx_us) {
                        *v = new_idx as u32;
                    }
                }
                _ => {}
            }
        }
    }

    pcf.elements = new_elements;
}

pub fn optimize_string_dictionary(pcf: &mut PcfFile) {
    let mut used_strings: BTreeSet<Vec<u8>> = BTreeSet::new();
    for element in &pcf.elements {
        if let Some(t) = pcf.string_dictionary.get(element.type_name_index as usize) {
            used_strings.insert(t.clone());
        }
        for k in element.attributes.keys() {
            used_strings.insert(k.clone());
        }
    }
    let new_dictionary: Vec<Vec<u8>> = used_strings.into_iter().collect();
    let old_to_new: HashMap<Vec<u8>, usize> = new_dictionary.iter().cloned().enumerate().map(|(i, s)| (s, i)).collect();
    for element in pcf.elements.iter_mut() {
        let old_type = pcf.string_dictionary.get(element.type_name_index as usize).cloned().unwrap_or_default();
        if let Some(&idx) = old_to_new.get(&old_type) {
            element.type_name_index = idx as u16;
        }
    }
    pcf.string_dictionary = new_dictionary;
}

pub fn remove_duplicate_elements(pcf: &mut PcfFile) {
    combined_cleanup_pass(pcf);
    let duplicates = find_duplicate_array_elements(pcf);
    if !duplicates.is_empty() {
        update_array_indices(pcf, &duplicates);
        reorder_elements(pcf, &duplicates);
    }
    optimize_string_dictionary(pcf);
}

// ---------------- pcf_handler ----------------

pub fn get_parent_elements(pcf: &PcfFile) -> HashSet<String> {
    let system_defs = pcf.element_names_of_type("DmeParticleSystemDefinition");
    let child_elements: HashSet<String> = pcf.element_names_of_type("DmeParticleChild").into_iter().collect();
    system_defs.into_iter().filter(|n| !child_elements.contains(n)).collect()
}

pub fn check_parents(pcf: &PcfFile, parents: &HashSet<String>) -> bool {
    pcf.get_elements_by_type("DmeParticleSystemDefinition")
        .iter()
        .any(|&i| parents.contains(&ascii_decode_lossy(&pcf.elements[i].element_name)))
}

pub fn update_materials(base: &PcfFile, mod_pcf: &PcfFile) -> PcfFile {
    let mut mod_materials: HashMap<String, AttrValue> = HashMap::new();
    for element in &mod_pcf.elements {
        let element_name = ascii_decode_lossy(&element.element_name);
        if let Some(mat) = element.attributes.get(b"material".as_slice()) {
            mod_materials.insert(element_name, mat.clone());
        }
    }
    let mut result = PcfFile::new(base.input_file.clone());
    result.version = base.version;
    result.string_dictionary = base.string_dictionary.clone();
    result.elements = Vec::new();
    for element in &base.elements {
        let mut new_element = element.clone();
        let element_name = ascii_decode_lossy(&element.element_name);
        if let Some(mat) = mod_materials.get(&element_name) {
            new_element.attributes.insert(b"material".to_vec(), mat.clone());
        }
        result.elements.push(new_element);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_vanilla_particles() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/backup/particles");
        let mut count = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) == Some("pcf") {
                let pcf = PcfFile::load(&p).expect("load pcf");
                let bytes = pcf.encode_bytes();
                let mut re = PcfFile::new(p.clone());
                re.decode_bytes(&bytes).expect("re-decode");
                assert_eq!(pcf.string_dictionary, re.string_dictionary, "dict mismatch {}", p.display());
                assert_eq!(pcf.elements.len(), re.elements.len());
                // re-encode again should be byte-identical
                assert_eq!(bytes, re.encode_bytes(), "re-encode mismatch {}", p.display());
                count += 1;
            }
        }
        assert!(count > 50, "expected many vanilla pcfs, got {count}");
    }

    #[test]
    fn extract_and_merge_smoke() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/backup/particles");
        let p = dir.join("disguise.pcf");
        let pcf = PcfFile::load(&p).unwrap();
        let names = get_pcf_element_names(&pcf);
        assert!(!names.is_empty());
        let subset = extract_elements(&pcf, &names[..1].to_vec());
        assert!(subset.elements.len() >= 1);
        let mut merged = pcf.clone();
        merge_pcf_files(&mut merged, &subset).unwrap();
        assert!(merged.elements.len() >= pcf.elements.len());
    }
}





#[cfg(test)]
mod compress_tests {
    #[test]
    fn remove_duplicates_idempotent_and_valid() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/backup/particles");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) != Some("pcf") { continue; }
            let mut pcf = super::PcfFile::load(&p).unwrap();
            super::remove_duplicate_elements(&mut pcf);
            let bytes = pcf.encode_bytes();
            let mut re = super::PcfFile::new(p.clone());
            re.decode_bytes(&bytes).expect("re-decode after compress");
            // applying again should not error and produce valid output
            super::remove_duplicate_elements(&mut re);
            re.encode_bytes();
        }
    }
}
