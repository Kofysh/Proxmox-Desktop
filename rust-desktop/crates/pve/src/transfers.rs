use std::io::{self, Read};
use std::sync::{Arc,atomic::{AtomicU64,AtomicBool, Ordering}};
use std::time::Instant;

#[derive(Default)]
struct State {
    sent: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
}

#[derive(Clone)]
pub struct Transfer(Arc<State>,Instant);

impl Default for Transfer {
    fn default() -> Self { Self(Arc::default(),Instant::now()) }
}

impl Transfer {
    pub fn status(&self) -> (u64,u64,f64) {
        let n = self.0.sent.load(Ordering::Relaxed);
        (n,self.0.total.load(Ordering::Relaxed),n as f64 / self.1.elapsed().as_secs_f64().max(0.1))
    }

    pub fn cancel(&self) { self.0.cancelled.store(true,Ordering::Release); }
    pub fn cancelled(&self) -> bool { self.0.cancelled.load(Ordering::Acquire) }
    pub(crate) fn reader<R:Read>(&self, source:R, len:u64) -> impl Read + use<R> {
        self.0.total.store(len,Ordering::Relaxed);
        Counting(source,self.clone())
    }
}

struct Counting<R>(R, Transfer);
impl<R:Read> Read for Counting<R> {
    fn read(&mut self,buf:&mut [u8]) -> io::Result<usize> {
        if self.1.cancelled() { return Err(io::Error::other("Transfer cancelled")); }
        let count = self.0.read(buf)?;
        self.1.0.sent.fetch_add(count as u64,Ordering::Relaxed);
        Ok(count)
    }
}

#[test]
fn transfer_stops_without_reading_more_data() {
    let transfer=Transfer::default();
    let mut reader=transfer.reader(&b"content"[..],7);
    let mut buf=[0;3];
    reader.read_exact(&mut buf).unwrap();
    assert_eq!(transfer.status().0,3);
    assert_eq!(transfer.status().1,7);
    transfer.cancel();
    assert!(reader.read(&mut buf).is_err());
    assert_eq!(transfer.status().0,3);
}
