//! GIVEN: what both ends of a connection agree on. You do not write this
//! module.
//!
//! TCP agrees on these in its handshake: the initial sequence number in
//! the SYN, the MSS and SACK-permitted as options. This transport has no
//! handshake, so both ends are given the same [`Config`], as a test gives
//! it, or as `rudp send` and `rudp recv` take it from the same flags. The
//! receive buffer is in it too: the sender's window before the first ACK
//! is the receiver's whole buffer, since no SYN-ACK has told it more.

use std::time::Duration;

/// The congestion control a sender uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Algorithm {
    /// No congestion control: a fixed window of this many bytes, for the
    /// milestones before 6. After a timeout it is one segment until the
    /// next ACK of new data.
    Fixed(usize),
    /// RFC 5681 (milestone 6).
    Reno,
    /// RFC 9438 (milestone 7). Fast convergence (section 4.7) "SHOULD be
    /// implemented", and "In network environments with only a single CUBIC
    /// flow and without any other traffic, fast convergence SHOULD be
    /// disabled".
    Cubic { fast_convergence: bool },
}

/// The parameters both ends share.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The connection id in every datagram. A datagram with another id
    /// is ignored.
    pub conn: u32,
    /// The sequence number of the first byte of the stream.
    pub isn: u32,
    /// The most payload bytes in one datagram: the SMSS of RFC 5681.
    pub mss: usize,
    /// Whether the receiver keeps out-of-order data and reports it in
    /// SACK blocks (RFC 2018). Without it, the receiver discards what
    /// arrives out of order and the transport is go-back-N.
    pub sack: bool,
    /// The receiver's buffer: the most bytes it holds that the
    /// application has not read, and so its largest window.
    pub recv_buffer: usize,
    /// The RTO before any RTT sample (RFC 6298 rule 2.1: 1 s).
    pub rto_initial: Duration,
    /// The least RTO (rule 2.4: 1 s; Linux uses 200 ms).
    pub rto_min: Duration,
    /// The greatest RTO (rule 2.5: at least 60 s).
    pub rto_max: Duration,
    /// The congestion control.
    pub algorithm: Algorithm,
}

impl Default for Config {
    /// Connection 1 from sequence number 0, segments of 1 200 bytes,
    /// SACK on, a 1 MiB receive buffer, RFC 6298's timer (1 s initial
    /// and least, 60 s greatest), and Reno.
    fn default() -> Config {
        Config {
            conn: 1,
            isn: 0,
            mss: 1_200,
            sack: true,
            recv_buffer: 1 << 20,
            rto_initial: Duration::from_secs(1),
            rto_min: Duration::from_secs(1),
            rto_max: Duration::from_secs(60),
            algorithm: Algorithm::Reno,
        }
    }
}
