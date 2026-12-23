//! Server-sent events as the providers stream them: the `data:` lines.

/// The `data:` lines in bytes that come split anywhere, inside a letter
/// too: a line is only read as text once it's whole.
#[derive(Default)]
pub(crate) struct DataLines {
    buf: Vec<u8>,
}

impl DataLines {
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// The stream is over: what's left is a line, newline or not.
    pub(crate) fn end(&mut self) {
        self.buf.push(b'\n');
    }

    /// The next whole line's data; other lines and empty data are skipped.
    pub(crate) fn next(&mut self) -> Option<String> {
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            let data = line.trim().strip_prefix("data:").unwrap_or("").trim();
            if !data.is_empty() {
                return Some(data.to_owned());
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_read_whole_however_the_bytes_are_split() {
        let sse = "event: x\ndata: {\"t\":\"på plass\"}\r\n\r\n: ping\ndata:\ndata: [DONE]";
        for size in [1, 3, 64] {
            let mut lines = DataLines::default();
            let mut read = Vec::new();
            for piece in sse.as_bytes().chunks(size) {
                lines.push(piece);
                while let Some(data) = lines.next() {
                    read.push(data);
                }
            }
            assert_eq!(read, ["{\"t\":\"på plass\"}"], "in pieces of {size}");
            lines.end();
            assert_eq!(lines.next().as_deref(), Some("[DONE]"));
            assert_eq!(lines.next(), None);
        }
    }
}
