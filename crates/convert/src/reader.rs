//! A cursor over the inflated `.dat` bytes with typed little-endian reads.

use std::fmt;

/// The marker before each length-prefixed string in DE2 files.
pub const STRING_MARKER: u16 = 0x0A60;

/// Why a read failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorKind {
    /// The data ended.
    End,
    /// A string did not start with [`STRING_MARKER`] but with this.
    Marker(u16),
    /// A count or value that cannot be right.
    Invalid(i64),
}

/// A failed read: what was being read, where, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DatError {
    /// The field being read.
    pub field: String,
    /// The offset into the inflated data where it starts.
    pub offset: usize,
    /// What went wrong.
    pub kind: ErrorKind,
}

impl fmt::Display for DatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::End => "the data ended".to_string(),
            ErrorKind::Marker(m) => format!("expected a string marker, found {m:#06x}"),
            ErrorKind::Invalid(v) => format!("invalid value {v}"),
        };
        write!(
            f,
            "reading {} at offset {}: {what}",
            self.field, self.offset
        )
    }
}

impl std::error::Error for DatError {}

/// The result of a read.
pub type Result<T> = std::result::Result<T, DatError>;

/// A cursor over bytes.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

macro_rules! read_number {
    ($($name:ident: $ty:ty),*) => {$(
        #[doc = concat!("Reads a little-endian `", stringify!($ty), "`.")]
        pub fn $name(&mut self, field: &str) -> Result<$ty> {
            let bytes = self.bytes(std::mem::size_of::<$ty>(), field)?;
            Ok(<$ty>::from_le_bytes(bytes.try_into().expect("the size was read")))
        }
    )*};
}

impl<'a> Reader<'a> {
    /// A reader at the start of `bytes`.
    pub fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    /// How far it has read.
    pub fn offset(&self) -> usize {
        self.at
    }

    /// How many bytes are left.
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.at
    }

    /// An error at the current offset.
    pub fn error(&self, field: &str, kind: ErrorKind) -> DatError {
        DatError {
            field: field.to_string(),
            offset: self.at,
            kind,
        }
    }

    /// The next `n` bytes.
    pub fn bytes(&mut self, n: usize, field: &str) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return Err(self.error(field, ErrorKind::End));
        }
        let bytes = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(bytes)
    }

    /// Skips `n` bytes.
    pub fn skip(&mut self, n: usize, field: &str) -> Result<()> {
        self.bytes(n, field).map(|_| ())
    }

    read_number!(u8: u8, i8: i8, u16: u16, i16: i16, u32: u32, i32: i32, f32: f32);

    /// A `char[n]` string, cut at the first NUL.
    pub fn fixed_string(&mut self, n: usize, field: &str) -> Result<String> {
        let bytes = self.bytes(n, field)?;
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(n);
        Ok(String::from_utf8_lossy(&bytes[..end]).into_owned())
    }

    /// A DE2 string: the marker, a `u16` length and the bytes.
    pub fn string(&mut self, field: &str) -> Result<String> {
        let start = self.at;
        let marker = self.u16(field)?;
        if marker != STRING_MARKER {
            self.at = start;
            return Err(self.error(field, ErrorKind::Marker(marker)));
        }
        let len = self.u16(field)?;
        self.fixed_string(usize::from(len), field)
    }

    /// `n` items read one after another.
    pub fn array<T>(
        &mut self,
        n: usize,
        mut item: impl FnMut(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        (0..n).map(|_| item(self)).collect()
    }

    /// A count that must not be negative.
    pub fn count(&mut self, value: i64, field: &str) -> Result<usize> {
        usize::try_from(value).map_err(|_| self.error(field, ErrorKind::Invalid(value)))
    }
}

/// A value read from the data by its type.
pub trait Field: Sized {
    /// Reads one value; `field` names it in errors.
    fn read(r: &mut Reader<'_>, field: &str) -> Result<Self>;
}

macro_rules! number_field {
    ($($ty:ident),*) => {$(
        impl Field for $ty {
            fn read(r: &mut Reader<'_>, field: &str) -> Result<Self> {
                r.$ty(field)
            }
        }
    )*};
}

number_field!(u8, i8, u16, i16, u32, i32, f32);

/// A DE2 string: the marker, a length and the bytes.
impl Field for String {
    fn read(r: &mut Reader<'_>, field: &str) -> Result<Self> {
        r.string(field)
    }
}

impl<T: Field, const N: usize> Field for [T; N] {
    fn read(r: &mut Reader<'_>, field: &str) -> Result<Self> {
        let items = r.array(N, |r| T::read(r, field))?;
        match items.try_into() {
            Ok(array) => Ok(array),
            Err(_) => unreachable!("exactly N items were read"),
        }
    }
}

/// Declares a record whose fields are read one after another in order.
#[macro_export]
macro_rules! record {
    ($(#[$meta:meta])* pub struct $name:ident { $($(#[$field_meta:meta])* pub $field:ident: $ty:ty,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: $ty,)*
        }

        impl $crate::reader::Field for $name {
            fn read(r: &mut $crate::reader::Reader<'_>, _field: &str) -> $crate::reader::Result<Self> {
                Ok($name {
                    $($field: <$ty as $crate::reader::Field>::read(r, concat!(stringify!($name), ".", stringify!($field)))?,)*
                })
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::{ErrorKind, Reader};

    #[test]
    fn integers_and_floats_are_little_endian() {
        let bytes = [1, 2, 0, 3, 0, 0, 0, 0xff, 0, 0, 0x80, 0x3f];
        let mut r = Reader::new(&bytes);
        assert_eq!(r.u8("a").unwrap(), 1);
        assert_eq!(r.u16("b").unwrap(), 2);
        assert_eq!(r.i32("c").unwrap(), 3);
        assert_eq!(r.i8("d").unwrap(), -1);
        assert_eq!(r.f32("e").unwrap(), 1.0);
        assert_eq!(r.remaining(), 0);
        assert_eq!(r.offset(), 12);
    }

    #[test]
    fn strings_come_fixed_or_with_a_length() {
        let bytes = [b'a', b'b', 0, 0, 0x60, 0x0a, 3, 0, b'x', b'y', b'z'];
        let mut r = Reader::new(&bytes);
        assert_eq!(r.fixed_string(4, "name").unwrap(), "ab");
        assert_eq!(r.string("file").unwrap(), "xyz");
    }

    #[test]
    fn reading_past_the_end_names_the_field() {
        let mut r = Reader::new(&[1, 2, 3]);
        r.u16("first").unwrap();
        let e = r.u32("second").unwrap_err();
        assert_eq!((e.field.as_str(), e.offset), ("second", 2));
        assert_eq!(e.kind, ErrorKind::End);
        assert!(e.to_string().contains("second"), "{e}");
    }

    #[test]
    fn bad_string_markers_are_errors() {
        let mut r = Reader::new(&[0, 0, 1, 0, b'x']);
        let e = r.string("name").unwrap_err();
        assert_eq!(e.kind, ErrorKind::Marker(0));
    }

    #[test]
    fn huge_counts_fail_without_reserving_memory() {
        let mut r = Reader::new(&[0; 8]);
        let e = r.array(usize::MAX, |r| r.u32("x")).unwrap_err();
        assert_eq!(e.kind, ErrorKind::End);
    }

    #[test]
    fn arrays_read_each_item() {
        let mut r = Reader::new(&[1, 0, 2, 0]);
        assert_eq!(r.array(2, |r| r.i16("x")).unwrap(), vec![1, 2]);
    }
}
