use base64::engine::general_purpose::STANDARD as BASE64;
use base64::{DecodeError, Engine};
use flate2::bufread::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{self, BufRead, BufReader, Read, Write};

pub fn zlib_encoder() -> ZlibEncoder<Vec<u8>> {
    // In APerf's usecase, compression level 3 gives the best size vs time tradeoff.
    ZlibEncoder::new(Vec::new(), Compression::new(3))
}

/// Splits a zlib stream into the base64 chunks stored in the report, since browsers parse many short
/// strings much faster than one long string.
pub fn base64_chunks(zlib_stream: &[u8]) -> Vec<String> {
    // The steam is splitted into 3MiB chunks. Any value that is a multiply of 3 can work here,
    // since base64 turns every 3 bytes into 4 characters, and such chunk size means no chunk
    // requires additional paddings and can be splitted and processed separately.
    // 3 MiB is a heuristic value, but in a simple benchmark it gave the lowest median for
    // processing latency.
    zlib_stream
        .chunks(3 * 1024 * 1024)
        .map(|chunk| BASE64.encode(chunk))
        .collect()
}

/// Decodes the base64 chunks of [`base64_chunks`] back into the zlib stream.
pub fn decode_base64_chunks(chunks: &[String]) -> Result<Vec<u8>, DecodeError> {
    let mut zlib_stream = Vec::new();
    for chunk in chunks {
        BASE64.decode_vec(chunk, &mut zlib_stream)?;
    }
    Ok(zlib_stream)
}

/// Writes LEB128 varints, and raw bytes such as strings, into a zlib stream.
pub struct VarintStream {
    encoder: ZlibEncoder<Vec<u8>>,
    buffer: Vec<u8>,
}

impl Default for VarintStream {
    fn default() -> Self {
        Self::new()
    }
}

impl VarintStream {
    const VARINT_BUFFER_SIZE: usize = 64 * 1024;

    pub fn new() -> Self {
        VarintStream {
            encoder: zlib_encoder(),
            buffer: Vec::with_capacity(Self::VARINT_BUFFER_SIZE + 10),
        }
    }

    pub fn write<T: Into<u64>>(&mut self, values: impl IntoIterator<Item = T>) {
        for value in values {
            let mut value = value.into();
            while value >= 0x80 {
                self.buffer.push(value as u8 | 0x80);
                value >>= 7;
            }
            self.buffer.push(value as u8);
            self.compress_full_buffer();
        }
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
        self.compress_full_buffer();
    }

    fn compress_full_buffer(&mut self) {
        if self.buffer.len() >= Self::VARINT_BUFFER_SIZE {
            self.encoder.write_all(&self.buffer).unwrap();
            self.buffer.clear();
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.encoder.write_all(&self.buffer).unwrap();
        self.encoder.finish().unwrap()
    }
}

/// Reads the LEB128 varints and raw bytes of a zlib stream written by [`VarintStream`].
pub struct VarintReader<'a> {
    reader: BufReader<ZlibDecoder<&'a [u8]>>,
}

impl<'a> VarintReader<'a> {
    pub fn new(zlib_stream: &'a [u8]) -> Self {
        VarintReader {
            reader: BufReader::new(ZlibDecoder::new(zlib_stream)),
        }
    }

    /// Reads the next `count` varints that must fit in `T`.
    pub fn read<T: TryFrom<u64>>(&mut self, count: usize) -> io::Result<Vec<T>> {
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;

        while values.len() < count {
            // Decode the varints that end in the buffer, and a byte at a time the one that
            // continues past it
            let mut length = 0;
            for bytes in self.reader.fill_buf()?.split_inclusive(|&byte| byte < 0x80) {
                if values.len() == count || bytes[bytes.len() - 1] >= 0x80 {
                    break;
                }
                values.push(to_value(decode_varint(bytes)?.0)?);
                length += bytes.len();
            }
            self.reader.consume(length);
            if length == 0 && values.len() < count {
                values.push(to_value(self.read_varint()?)?);
            }
        }

        Ok(values)
    }

    /// Reads the next `length` bytes as a UTF-8 string.
    pub fn read_string(&mut self, length: usize) -> io::Result<String> {
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(length)
            .map_err(|_| io::ErrorKind::OutOfMemory)?;
        (&mut self.reader)
            .take(length as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() < length {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
    }

    fn read_varint(&mut self) -> io::Result<u64> {
        let mut bytes = [0; MAX_VARINT_BYTES];
        for length in 1..=MAX_VARINT_BYTES {
            bytes[length - 1] = self.read_byte()?;
            if bytes[length - 1] < 0x80 {
                return Ok(decode_varint(&bytes[..length])?.0);
            }
        }
        Err(io::ErrorKind::InvalidData.into())
    }

    fn read_byte(&mut self) -> io::Result<u8> {
        let byte = *self
            .reader
            .fill_buf()?
            .first()
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.reader.consume(1);
        Ok(byte)
    }
}

/// A value that must fit in `T`.
fn to_value<T: TryFrom<u64>>(value: u64) -> io::Result<T> {
    T::try_from(value).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// A 64-bit value takes up to 10 bytes as a LEB128 varint.
const MAX_VARINT_BYTES: usize = 10;

/// Decodes the LEB128 varint at the start of `bytes`, and returns it with its length in bytes.
fn decode_varint(bytes: &[u8]) -> io::Result<(u64, usize)> {
    let mut value = 0;
    for (i, &byte) in bytes.iter().take(MAX_VARINT_BYTES).enumerate() {
        value |= u64::from(byte & 0x7f) << (7 * i);
        if byte < 0x80 {
            return Ok((value, i + 1));
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The zlib stream of the raw bytes
    fn zlib_stream(bytes: &[u8]) -> Vec<u8> {
        let mut stream = VarintStream::new();
        stream.write_bytes(bytes);
        stream.finish()
    }

    #[test]
    fn test_varints_and_strings_round_trip() {
        // Varints of 1 to 7 bytes, enough to compress several buffers of VARINT_BUFFER_SIZE
        let values: Vec<u64> = (0..100_000u64).map(|i| i * i * 7919).collect();
        let name = "frame ñame";
        let mut stream = VarintStream::new();
        stream.write(values.iter().copied());
        stream.write_bytes(name.as_bytes());
        stream.write([u64::MAX, 0]);

        let zlib_stream = stream.finish();
        let mut reader = VarintReader::new(&zlib_stream);
        assert_eq!(reader.read::<u64>(values.len()).unwrap(), values);
        assert_eq!(reader.read_string(name.len()).unwrap(), name);
        assert_eq!(reader.read::<u64>(2).unwrap(), [u64::MAX, 0]);
        let error = reader.read::<u64>(1).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn test_invalid_data_is_rejected() {
        let error_kind = |result: io::Result<Vec<u64>>| result.unwrap_err().kind();
        // A varint cut off, one longer than 64 bits, more values than bytes left, and a count
        // that cannot be allocated
        let read = |bytes: &[u8], count| VarintReader::new(&zlib_stream(bytes)).read(count);
        assert_eq!(
            error_kind(read(&[0x80, 0x80], 1)),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(error_kind(read(&[0x80; 11], 1)), io::ErrorKind::InvalidData);
        let mut too_long = [0x80; 12];
        too_long[11] = 0x01;
        assert_eq!(error_kind(read(&too_long, 1)), io::ErrorKind::InvalidData);
        assert_eq!(error_kind(read(&[0x01], 2)), io::ErrorKind::UnexpectedEof);
        assert_eq!(
            error_kind(read(&[0x01], usize::MAX)),
            io::ErrorKind::OutOfMemory
        );

        // A value that does not fit in the type
        let mut stream = VarintStream::new();
        stream.write([1u64 << 32]);
        let big_value = stream.finish();
        let error = VarintReader::new(&big_value).read::<u32>(1).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        // A string past the end, and bytes that are not UTF-8
        let read_string =
            |bytes: &[u8], length| VarintReader::new(&zlib_stream(bytes)).read_string(length);
        assert_eq!(
            read_string(b"abc", 4).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
        assert_eq!(
            read_string(&[0xff], 1).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );

        // Not a zlib stream, and not base64
        assert!(VarintReader::new(b"not zlib").read::<u64>(1).is_err());
        assert!(decode_base64_chunks(&["not base64!".to_string()]).is_err());
    }

    #[test]
    fn test_base64_chunks_round_trip() {
        // 7 MiB: two full chunks of 3 MiB and a shorter last one
        let zlib_stream: Vec<u8> = (0..7 * 1024 * 1024u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let chunks = base64_chunks(&zlib_stream);
        assert_eq!(chunks.len(), 3);
        assert_eq!(decode_base64_chunks(&chunks).unwrap(), zlib_stream);
        assert!(decode_base64_chunks(&base64_chunks(&[]))
            .unwrap()
            .is_empty());
    }
}
