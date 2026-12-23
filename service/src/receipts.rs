//! Receipts: one line for every tool call, allowed or refused.
//!
//! Each line carries the hash of the line before it, so an edit or a removal
//! in the middle shows up in `verify`. Cutting lines off the end does not;
//! compare the last hash with a copy kept elsewhere to detect that.
//! File contents and search text are never recorded.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use rustix::fs::{flock, fstat, open, FileType, FlockOperation, Mode, OFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::clock;
use crate::fault::{Fault, Outcome};

const START: &str = "start";
const TAIL_BYTES: u64 = 32 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub seq: u64,
    pub time: String,
    /// What the client called itself. Nothing verifies this name.
    pub client: String,
    pub tool: String,
    pub grant: String,
    pub target: String,
    pub outcome: String,
    pub previous: String,
    #[serde(default)]
    pub hash: String,
}

impl Receipt {
    fn digest(&self) -> Outcome<String> {
        let mut bare = self.clone();
        bare.hash.clear();
        let bytes = serde_json::to_vec(&bare).map_err(|_| broken("cannot be encoded"))?;
        Ok(hex(&Sha256::digest(&bytes)))
    }
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// The opposite of `hex`. Nothing for anything but pairs of lowercase digits.
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: &u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| match pair {
            [high, low] => Some(digit(high)? << 4 | digit(low)?),
            _ => None,
        })
        .collect()
}

fn broken(why: &str) -> Fault {
    Fault::unavailable(format!("The receipt log {why}, so nothing is shared."))
}

fn clip(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

#[derive(Debug, Clone)]
pub struct Entry<'a> {
    pub client: &'a str,
    pub tool: &'a str,
    pub grant: &'a str,
    pub target: &'a str,
    pub outcome: &'a str,
}

#[derive(Debug, Clone)]
pub struct Receipts {
    path: PathBuf,
}

impl Receipts {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Append one receipt. The caller must withhold its result if this fails.
    pub fn append(&self, entry: &Entry<'_>) -> Outcome<Receipt> {
        let fd = open(
            &self.path,
            OFlags::RDWR
                | OFlags::CREATE
                | OFlags::APPEND
                | OFlags::NOFOLLOW
                | OFlags::NONBLOCK
                | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )
        .map_err(|_| broken("cannot be opened"))?;
        check_private(&fd)?;
        flock(&fd, FlockOperation::LockExclusive).map_err(|_| broken("cannot be locked"))?;
        let mut file = File::from(fd);
        let last = last_receipt(&mut file)?;
        let mut receipt = Receipt {
            seq: last
                .as_ref()
                .map_or(1, |receipt| receipt.seq.saturating_add(1)),
            time: clock::format_utc(clock::now()),
            client: clip(entry.client, 64),
            tool: clip(entry.tool, 64),
            grant: clip(entry.grant, 64),
            target: clip(entry.target, 512),
            outcome: clip(entry.outcome, 64),
            previous: last.map_or_else(|| START.to_string(), |receipt| receipt.hash),
            hash: String::new(),
        };
        receipt.hash = receipt.digest()?;
        let mut line = serde_json::to_vec(&receipt).map_err(|_| broken("cannot be encoded"))?;
        line.push(b'\n');
        file.write_all(&line)
            .map_err(|_| broken("cannot be written"))?;
        Ok(receipt)
    }
}

fn check_private(fd: &impl std::os::fd::AsFd) -> Outcome<()> {
    let stat = fstat(fd).map_err(|_| broken("cannot be checked"))?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || stat.st_uid != rustix::process::geteuid().as_raw()
        || stat.st_mode & 0o077 != 0
    {
        return Err(broken("is not a private file of this account"));
    }
    Ok(())
}

fn last_receipt(file: &mut File) -> Outcome<Option<Receipt>> {
    let length = file
        .seek(SeekFrom::End(0))
        .map_err(|_| broken("cannot be read"))?;
    if length == 0 {
        return Ok(None);
    }
    let from = length.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from))
        .map_err(|_| broken("cannot be read"))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)
        .map_err(|_| broken("cannot be read"))?;
    let Some(body) = tail.strip_suffix(b"\n") else {
        return Err(broken("ends in an unfinished line"));
    };
    let line = body.rsplit(|byte| *byte == b'\n').next().unwrap_or(body);
    let receipt: Receipt = serde_json::from_slice(line).map_err(|_| broken("is damaged"))?;
    if receipt.digest()? != receipt.hash {
        return Err(broken("was changed"));
    }
    Ok(Some(receipt))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub count: u64,
    pub last_hash: String,
}

/// Check every line and the links between them.
pub fn verify(path: &Path) -> Outcome<Verified> {
    let file = File::open(path).map_err(|_| broken("cannot be opened"))?;
    let mut previous = START.to_string();
    let mut count = 0_u64;
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|_| broken("cannot be read"))?;
        let number = count + 1;
        let bad = |why: &str| Fault::new("tampered", format!("Receipt {number} {why}."));
        let receipt: Receipt = serde_json::from_str(&line).map_err(|_| bad("is damaged"))?;
        if receipt.seq != number || receipt.previous != previous {
            return Err(bad("does not follow the one before it"));
        }
        if receipt.digest()? != receipt.hash {
            return Err(bad("was changed"));
        }
        previous = receipt.hash;
        count = number;
    }
    Ok(Verified {
        count,
        last_hash: previous,
    })
}
