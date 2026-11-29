//! NBT as `prismarine-nbt` 2.8 reads and writes it (the npm package electron/servers.cjs uses):
//! `parse` guesses big-endian (Java), little-endian, then little-endian varint (Bedrock), and
//! `simplify` turns the result into plain values.
//!
//! Values come back in the shape the JS code sees after `simplify`, with the JS conversions
//! the callers apply (`String(x)`, `Number(x)`, truthiness).

use crate::js;
use std::io::Read;

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// A missing value, or one read for an unknown tag type.
    Undef,
    /// byte, short, int (incl. Bedrock zigzag ints), float, double.
    Num(f64),
    /// A 64-bit long (prismarine's SignedBigInt: an array object that prints as the number).
    Long(i64),
    /// A Bedrock zigzag long, a real BigInt.
    BigInt(i128),
    Str(String),
    /// A list or array tag.
    Arr(Vec<Val>),
    /// A list of `count` values of a tag type that has no payload.
    Voids(usize),
    /// A compound: names in first-seen order, a repeated name keeps its first place.
    Obj(Vec<(String, Val)>),
}

impl Val {
    pub fn get(&self, key: &str) -> Option<&Val> {
        match self {
            Val::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn truthy(&self) -> bool {
        match self {
            Val::Undef => false,
            Val::Num(x) => *x != 0.0 && !x.is_nan(),
            Val::BigInt(x) => *x != 0,
            Val::Str(s) => !s.is_empty(),
            Val::Long(_) | Val::Arr(_) | Val::Voids(_) | Val::Obj(_) => true,
        }
    }

    /// `String(x)`.
    pub fn to_js_string(&self) -> String {
        match self {
            Val::Undef => "undefined".into(),
            Val::Num(x) => js::number_to_string(*x),
            Val::Long(x) => x.to_string(),
            Val::BigInt(x) => x.to_string(),
            Val::Str(s) => s.clone(),
            Val::Arr(items) => items.iter().map(|v| if *v == Val::Undef { String::new() } else { v.to_js_string() }).collect::<Vec<_>>().join(","),
            Val::Voids(n) => ",".repeat(n.saturating_sub(1)),
            Val::Obj(_) => "[object Object]".into(),
        }
    }

    /// `Number(x)`.
    pub fn to_number(&self) -> f64 {
        match self {
            Val::Undef => f64::NAN,
            Val::Num(x) => *x,
            Val::Long(x) => *x as f64,
            Val::BigInt(x) => *x as f64,
            Val::Str(s) => js::string_to_number(s),
            Val::Arr(_) | Val::Voids(_) => js::string_to_number(&self.to_js_string()),
            Val::Obj(_) => f64::NAN,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fmt {
    Big,
    Little,
    Varint,
}

struct Reader<'a> {
    buf: &'a [u8],
    fmt: Fmt,
}

type R<T> = Result<(T, i64), String>;

fn partial() -> String {
    "PartialReadError".into()
}

impl Reader<'_> {
    fn bytes(&self, off: i64, n: i64) -> Result<&[u8], String> {
        if off < 0 || off + n > self.buf.len() as i64 {
            return Err(partial());
        }
        Ok(&self.buf[off as usize..(off + n) as usize])
    }

    fn i8(&self, off: i64) -> R<i8> {
        Ok((self.bytes(off, 1)?[0] as i8, 1))
    }

    fn fixed<const N: usize>(&self, off: i64) -> Result<[u8; N], String> {
        let mut a: [u8; N] = self.bytes(off, N as i64)?.try_into().unwrap();
        if self.fmt != Fmt::Big {
            a.reverse();
        }
        Ok(a)
    }

    fn i16(&self, off: i64) -> R<i16> {
        Ok((i16::from_be_bytes(self.fixed(off)?), 2))
    }
    fn u16(&self, off: i64) -> R<u16> {
        Ok((u16::from_be_bytes(self.fixed(off)?), 2))
    }
    fn i32(&self, off: i64) -> R<i32> {
        Ok((i32::from_be_bytes(self.fixed(off)?), 4))
    }
    fn i64(&self, off: i64) -> R<i64> {
        Ok((i64::from_be_bytes(self.fixed(off)?), 8))
    }
    fn f32(&self, off: i64) -> R<f32> {
        Ok((f32::from_be_bytes(self.fixed(off)?), 4))
    }
    fn f64(&self, off: i64) -> R<f64> {
        Ok((f64::from_be_bytes(self.fixed(off)?), 8))
    }

    /// protodef's varint: JS `|=` with `<<` (32-bit, shift taken mod 32), up to a 64-bit shift.
    fn varint(&self, off: i64) -> R<i32> {
        let (mut result, mut shift, mut cursor) = (0i32, 0u32, off);
        loop {
            let byte = self.bytes(cursor, 1)?[0];
            result |= ((byte & 0x7f) as i32).wrapping_shl(shift % 32);
            cursor += 1;
            if byte & 0x80 == 0 {
                return Ok((result, cursor - off));
            }
            shift += 7;
            if shift > 64 {
                return Err(partial());
            }
        }
    }

    fn zigzag32(&self, off: i64) -> R<i32> {
        let (v, n) = self.varint(off)?;
        Ok((((v as u32) >> 1) as i32 ^ -(v & 1), n))
    }

    fn zigzag64(&self, off: i64) -> R<i128> {
        let (mut result, mut shift, mut cursor) = (0i128, 0u32, off);
        loop {
            let byte = self.bytes(cursor, 1)?[0];
            result |= ((byte & 0x7f) as i128) << shift;
            cursor += 1;
            if byte & 0x80 == 0 {
                return Ok(((result >> 1) ^ -(result & 1), cursor - off));
            }
            shift += 7;
            if shift > 63 {
                return Err("varint is too big".into());
            }
        }
    }

    /// Array/list/string counts.
    fn count(&self, off: i64) -> R<i64> {
        match self.fmt {
            Fmt::Varint => self.zigzag32(off).map(|(v, n)| (v as i64, n)),
            _ => self.i32(off).map(|(v, n)| (v as i64, n)),
        }
    }

    fn string(&self, off: i64) -> R<String> {
        let (count, size) = match self.fmt {
            Fmt::Varint => self.varint(off).map(|(v, n)| (v as i64, n))?,
            _ => self.u16(off).map(|(v, n)| (v as i64, n))?,
        };
        let start = off + size;
        if start + count > self.buf.len() as i64 {
            return Err(partial());
        }
        // `buffer.toString('utf8', start, end)` with end before start is "".
        let text = if count > 0 { String::from_utf8_lossy(&self.buf[start as usize..(start + count) as usize]).into_owned() } else { String::new() };
        Ok((text, count + size))
    }

    /// The tag type byte, mapped like prismarine's `nbtMapper`: unknown numbers stay numbers.
    fn tag_type(&self, off: i64) -> R<i8> {
        self.i8(off)
    }

    fn array(&self, off: i64, elem: &dyn Fn(i64) -> R<Val>) -> R<Val> {
        let (count, count_size) = self.count(off)?;
        if count > 0xffffff {
            return Err(format!("array size is abnormally large, not reading: {count}"));
        }
        let mut items = Vec::new();
        let mut size = count_size;
        for _ in 0..count.max(0) {
            let (v, n) = elem(off + size)?;
            items.push(v);
            size += n;
        }
        Ok((Val::Arr(items), size))
    }

    /// The payload of a tag of type `t`.
    fn payload(&self, t: i8, off: i64) -> R<Val> {
        let num = |r: R<f64>| r.map(|(v, n)| (Val::Num(v), n));
        match t {
            1 => num(self.i8(off).map(|(v, n)| (v as f64, n))),
            2 => num(self.i16(off).map(|(v, n)| (v as f64, n))),
            3 => match self.fmt {
                Fmt::Varint => num(self.zigzag32(off).map(|(v, n)| (v as f64, n))),
                _ => num(self.i32(off).map(|(v, n)| (v as f64, n))),
            },
            4 => match self.fmt {
                Fmt::Varint => self.zigzag64(off).map(|(v, n)| (Val::BigInt(v), n)),
                _ => self.i64(off).map(|(v, n)| (Val::Long(v), n)),
            },
            5 => num(self.f32(off).map(|(v, n)| (v as f64, n))),
            6 => num(self.f64(off)),
            7 => self.array(off, &|o| self.i8(o).map(|(v, n)| (Val::Num(v as f64), n))),
            8 => self.string(off).map(|(s, n)| (Val::Str(s), n)),
            9 => {
                let (et, n0) = self.tag_type(off)?;
                let (count, count_size) = self.count(off + n0)?;
                if count > 0xffffff {
                    return Err(format!("array size is abnormally large, not reading: {count}"));
                }
                if !(1..=12).contains(&et) {
                    // No payload: `count` undefined values.
                    return Ok((Val::Voids(count.max(0) as usize), n0 + count_size));
                }
                let mut items = Vec::new();
                let mut size = n0 + count_size;
                for _ in 0..count.max(0) {
                    let (v, n) = self.payload(et, off + size)?;
                    items.push(v);
                    size += n;
                }
                Ok((Val::Arr(items), size))
            }
            10 => self.compound(off),
            11 => self.array(off, &|o| {
                // intArray elements are plain (l)i32 even in the varint format.
                Ok((Val::Num(i32::from_be_bytes(self.fixed(o)?) as f64), 4))
            }),
            12 => self.array(off, &|o| Ok((Val::Long(i64::from_be_bytes(self.fixed(o)?)), 8))),
            _ => Ok((Val::Undef, 0)),
        }
    }

    fn compound(&self, mut off: i64) -> R<Val> {
        let mut fields: Vec<(String, Val)> = Vec::new();
        let mut size = 0;
        while off != self.buf.len() as i64 {
            let (t, n) = self.i8(off)?;
            if t == 0 {
                size += n;
                break;
            }
            if t > 20 {
                return Err(format!("Invalid tag: {t} > 20"));
            }
            let ((name, v), tag_size) = self.named_tag(off)?;
            off += tag_size;
            size += tag_size;
            // `obj[name] = v`: "__proto__" sets the prototype instead of a key, so it vanishes.
            if name == "__proto__" {
                continue;
            }
            match fields.iter_mut().find(|(k, _)| *k == name) {
                Some(slot) => slot.1 = v,
                None => fields.push((name, v)),
            }
        }
        Ok((Val::Obj(fields), size))
    }

    /// type byte, name, payload.
    fn named_tag(&self, off: i64) -> R<(String, Val)> {
        let (t, n0) = self.tag_type(off)?;
        let (name, n1) = self.string(off + n0)?;
        if name.contains('\0') {
            return Err("unexpected tag end".into());
        }
        let (v, n2) = if t == 0 { (Val::Undef, 0) } else { self.payload(t, off + n0 + n1)? };
        Ok(((name, v), n0 + n1 + n2))
    }
}

fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    flate2::read::MultiGzDecoder::new(data).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// `parseAs(data, fmt)`: the root value and how many bytes it took. Gzipped input is
/// unpacked first and then read from its start.
fn parse_as(data: &[u8], start: usize, fmt: Fmt) -> Result<(Val, i64, Option<Vec<u8>>), String> {
    let (owned, start) = if data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b { (Some(gunzip(data)?), 0) } else { (None, start) };
    let buf = owned.as_deref().unwrap_or(data);
    let reader = Reader { buf, fmt };
    let ((_, v), size) = reader.named_tag(start as i64)?;
    Ok((v, size, owned))
}

/// `nbt.simplify((await nbt.parse(buf)).parsed)`.
pub fn parse_simplified(data: &[u8]) -> Result<Val, String> {
    // Bedrock level.dat header: 8 bytes, then little-endian.
    if data.len() >= 4 && data[1] == 0 && data[2] == 0 && data[3] == 0 {
        return parse_as(data, 8, Fmt::Little).map(|(v, _, _)| v);
    }
    // The read must end at the end of the data or before another compound tag. Unpacked gzip
    // data skips this check (prismarine looks for the end on a buffer with no start offset).
    let verify = |(v, size, unzipped): (Val, i64, Option<Vec<u8>>)| -> Result<Val, String> {
        if unzipped.is_some() {
            return Ok(v);
        }
        let len = data.len() as i64;
        let next = if size >= 0 { data.get(size as usize) } else { None };
        if size < len && next != Some(&0x0a) {
            return Err(format!("Unexpected EOF at {size}"));
        }
        Ok(v)
    };
    let first = parse_as(data, 0, Fmt::Big).and_then(verify);
    first
        .or_else(|e| parse_as(data, 0, Fmt::Little).and_then(verify).map_err(|_| e))
        .or_else(|e| parse_as(data, 0, Fmt::Varint).and_then(verify).map_err(|_| e))
}

/// Writer for the one shape X Client writes: a root compound holding a `servers` list of
/// compounds with string and byte fields, in big-endian.
pub enum Field {
    Str(String),
    Byte(i8),
}

pub fn write_server_list(servers: &[Vec<(String, Field)>]) -> Result<Vec<u8>, String> {
    fn put_str(out: &mut Vec<u8>, s: &str) -> Result<(), String> {
        let len = u16::try_from(s.len()).map_err(|_| format!("RangeError: string too long ({} bytes)", s.len()))?;
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(s.as_bytes());
        Ok(())
    }
    let mut out = vec![10];
    put_str(&mut out, "")?;
    out.push(9);
    put_str(&mut out, "servers")?;
    out.push(10);
    out.extend_from_slice(&(servers.len() as i32).to_be_bytes());
    for fields in servers {
        for (name, value) in fields {
            match value {
                Field::Str(s) => {
                    out.push(8);
                    put_str(&mut out, name)?;
                    put_str(&mut out, s)?;
                }
                Field::Byte(b) => {
                    out.push(1);
                    put_str(&mut out, name)?;
                    out.push(*b as u8);
                }
            }
        }
        out.push(0);
    }
    out.push(0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let list = vec![vec![("name".to_string(), Field::Str("A".into())), ("ip".to_string(), Field::Str("a.net".into())), ("acceptTextures".to_string(), Field::Byte(1))]];
        let bytes = write_server_list(&list).unwrap();
        let v = parse_simplified(&bytes).unwrap();
        let Some(Val::Arr(servers)) = v.get("servers") else { panic!("{v:?}") };
        assert_eq!(servers[0].get("ip"), Some(&Val::Str("a.net".into())));
        assert_eq!(servers[0].get("acceptTextures"), Some(&Val::Num(1.0)));
    }

    #[test]
    fn long_prints_as_number() {
        assert_eq!(Val::Long(-5).to_js_string(), "-5");
        assert_eq!(Val::Arr(vec![Val::Num(1.0), Val::Undef, Val::Str("x".into())]).to_js_string(), "1,,x");
    }
}
