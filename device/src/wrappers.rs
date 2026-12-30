use crate::stack_string::StackString;
use device_common::Packet;
use scall::{self, syscall_nofail};
use std::{mem::size_of, slice, time::Duration};

pub type ResourceID = usize;

pub type FilePath = StackString<128>;

macro_rules! syscall {
    ($call:ident, [$($args:expr),*], [$($allow:ident),*], $e_val:literal, $marker:literal) => {
        match unsafe { scall::syscall!($call, $($args as usize),*) } {
            Ok(result) => result,
            Err(error) => {
                if ![$($allow),*].contains(&(error as u8)) {
                    panic!(
                        "Error: wrappers.{} ({}, error: {})",
                        $marker,
                        stringify!($call),
                        error,
                    );
                } else { $e_val }
            }
        }
    };
}

macro_rules! syscall_noreturn {
    ($call:ident, [$($args:expr),*], [$($allow:ident),*], $marker:literal) => {
        if let Err(error) = unsafe { scall::syscall!($call, $($args as usize),*) } {
            if ![$($allow),*].contains(&(error as u8)) {
                exit(error as u8);
                panic!(
                    "Error: wrappers.{} ({}, error: {})",
                    $marker,
                    stringify!($call),
                    error,
                );
            }
        }
    };
}

const AF_UNIX: u8 = 1;
const SOCK_STREAM: u8 = 1;
const AT_FDCWD: i8 = -100;
const F_GETFL: u8 = 3;
const F_SETFL: u8 = 4;
const O_NONBLOCK: u16 = 2048;

const EWOULDBLOCK: u8 = 11;
const EINTR: u8 = 4;
const EAGAIN: u8 = 11;

#[repr(C)]
#[allow(dead_code)]
struct SocketAddress {
    family: u16,
    path: [u8; 108],
}

pub struct IPCSocket {
    fd: ResourceID,
}

impl IPCSocket {
    pub fn new(path: &FilePath, queue_depth: usize) -> Self {
        let fd = syscall!(SOCKET, [AF_UNIX, SOCK_STREAM, 0], [], 0, "IPCSocket.new");
        let mut address = SocketAddress {
            family: AF_UNIX as u16,
            path: [0; 108],
        };
        let len = path.len();
        assert!(len < 108, "IPCSocket.new (path.len > 107)");
        address.path[..len].copy_from_slice(path.as_str().as_bytes());
        syscall_noreturn!(BIND, [fd, &address as *const SocketAddress, size_of::<SocketAddress>()], [], "IPCSocket.new");
        syscall_noreturn!(FCHMODAT, [AT_FDCWD, path.as_str().as_bytes().as_ptr(), 0x666, 0], [], "IPCSocket.new");
        syscall_noreturn!(LISTEN, [fd, queue_depth], [], "IPCSocket.new");
        let flags = syscall!(FCNTL, [fd, F_GETFL], [], 0, "IPCSocket.new");
        syscall_noreturn!(FCNTL, [fd, F_SETFL, flags | (O_NONBLOCK as usize)], [], "IPCSocket.new");
        Self { fd }
    }

    pub fn accept_connection(&self) -> Option<Connection> {
        let fd = syscall!(ACCEPT, [self.fd, 0, 0], [EWOULDBLOCK], 0, "IPCSocket.accept_connection");
        if fd > 0 { Some(Connection { fd }) } else { None }
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

#[derive(Copy, Clone, PartialEq)]
pub struct Connection {
    fd: ResourceID,
}

impl Connection {
    pub fn receive(&self) -> Option<Packet> {
        let mut packet = Packet::default();
        if read(self.fd, &mut packet) == packet.len() {
            Some(packet)
        } else {
            None
        }
    }

    pub fn send(&self, packet: &Packet) {
        write(self.fd, packet);
    }

    pub fn close(&self) {
        close(self.fd);
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

#[repr(C)]
#[allow(dead_code)]
struct NetlinkSocketAddress {
    family: u16,
    pad: u8,
    pid: u32,
    groups: u32,
}

const AF_NETLINK: u8 = 16;
const SOCK_RAW: u8 = 3;
const NETLINK_KOBJECT_UEVENT: u8 = 15;

pub struct NetlinkSocket {
    fd: ResourceID,
}

impl NetlinkSocket {
    pub fn new() -> Self {
        let fd = syscall!(SOCKET, [AF_NETLINK, SOCK_RAW, NETLINK_KOBJECT_UEVENT], [], 0, "NetlinkSocket.new");
        let socket_address = NetlinkSocketAddress {
            family: AF_NETLINK as u16,
            pad: 0,
            pid: 0,
            groups: 1,
        };
        let size = size_of::<NetlinkSocketAddress>();
        syscall_noreturn!(BIND, [fd, &socket_address as *const NetlinkSocketAddress, size], [], "NetlinkSocket.new");
        Self { fd }
    }

    pub fn read(&self, message: &mut [u8]) -> usize {
        read(self.fd, message)
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

#[repr(C)]
#[derive(Default)]
#[allow(dead_code)]
struct Stat {
    st_dev: u64,
    st_ino: u64,
    st_nlink: u64,
    st_mode: u32,
    st_uid: u32,
    st_gid: u32,
    _pad1: i32,
    st_rdev: u64,
    st_size: i64,
    st_blksize: i64,
    st_blocks: i64,
    st_atime: i64,
    st_atime_nsec: i64,
    st_mtime: i64,
    st_mtime_nsec: i64,
    st_ctime: i64,
    st_ctime_nsec: i64,
    _pad2: [i64; 3],
}

const F_OK: u8 = 0;
const S_IFMT: u32 = 61440;
const S_IFREG: u32 = 32768;
const LOCK_EX: u8 = 2;
const LOCK_NB: u8 = 4;
const SEEK_SET: u8 = 0;
const O_RDONLY: u32 = 0;

pub struct File {
    fd: ResourceID,
}

impl File {
    pub fn exist(file: &FilePath) -> bool {
        syscall!(FACCESSAT, [AT_FDCWD, file.as_str().as_bytes().as_ptr(), F_OK], [ENOENT], 1, "File.exist") == 0
    }

    pub fn is_file(path: &FilePath) -> bool {
        let mut stat = Stat::default();
        syscall_noreturn!(NEWFSTATAT, [AT_FDCWD, path.as_str().as_bytes().as_ptr(), &mut stat as *const Stat, 0], [], "File.is_file");
        (stat.st_mode & S_IFMT) == S_IFREG
    }

    pub fn size(file: &FilePath) -> usize {
        let mut stat = Stat::default();
        syscall_noreturn!(NEWFSTATAT, [AT_FDCWD, file.as_str().as_bytes().as_ptr(), &mut stat as *const Stat, 0], [], "File.size");
        stat.st_size as usize
    }

    pub fn delete(file: &FilePath) {
        syscall_noreturn!(UNLINKAT, [AT_FDCWD, file.as_str().as_bytes().as_ptr(), 0], [], "File.delete");
    }

    pub fn open(file: &FilePath, mode: OpenMode) -> Self {
        Self {
            fd: syscall!(OPENAT, [AT_FDCWD, file.as_str().as_bytes().as_ptr(), mode, 0x1a4], [], 0, "File.open"),
        }
    }

    pub fn lock(&self) -> bool {
        syscall!(FLOCK, [self.fd, LOCK_EX | LOCK_NB], [EWOULDBLOCK], 1, "File.lock") == 0
    }

    pub fn seek(&self, position: u64) {
        syscall_noreturn!(LSEEK, [self.fd, position, SEEK_SET], [], "File.seek")
    }

    pub fn truncate(&self, length: u64) {
        syscall_noreturn!(FTRUNCATE, [self.fd, length], [], "File.trim");
    }

    pub fn read(&self, bytes: &mut [u8]) -> usize {
        read(self.fd, bytes)
    }

    pub fn write(&self, bytes: &[u8]) {
        write(self.fd, bytes)
    }

    pub fn close(&self) {
        close(self.fd);
    }
}

#[repr(C, packed)]
struct LinuxDirent64 {
    d_ino: u64,
    d_off: i64,
    d_reclen: u16,
    d_type: u8,
}

const O_DIRECTORY: u32 = 65536;

const ENOENT: u8 = 2;

pub struct Directory {
    fd: ResourceID,
    data: DirBuffer,
    len: i16,
    pos: i16,
}

type DirBuffer = [u8; 256];

impl Directory {
    pub fn open(path: &str) -> Self {
        let path = FilePath::from(path);
        Self {
            fd: syscall!(OPENAT, [AT_FDCWD, path.as_str().as_bytes().as_ptr(), O_RDONLY | O_DIRECTORY, 0], [], 0, "Directory.open"),
            data: [0u8; 256],
            len: 0,
            pos: -1,
        }
    }

    pub fn get_entry(&mut self) -> Option<&str> {
        loop {
            if self.pos == -1 || self.pos >= self.len {
                let size = size_of::<DirBuffer>();
                let len = syscall!(GETDENTS64, [self.fd, &mut self.data as *mut DirBuffer, size], [], 0, "Directory.get_entry");
                if len == 0 {
                    return None;
                }
                self.len = len as i16;
                self.pos = 0;
            }

            let header = unsafe { self.data.as_ptr().add(self.pos as usize) };

            let record_len = unsafe { &*(header as *const LinuxDirent64) }.d_reclen as usize;
            let header_len = size_of::<LinuxDirent64>();
            let name_len = record_len - header_len;

            self.pos += record_len as i16;

            let name_slice = unsafe { slice::from_raw_parts(header.add(header_len), name_len) };

            if let Some(len) = name_slice.iter().rposition(|&b| b != 0)
                && let Ok(name) = str::from_utf8(&name_slice[..=len])
                && ![".", ".."].contains(&name)
            {
                return Some(name);
            }
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        close(self.fd);
    }
}

#[repr(u8)]
pub enum OpenMode {
    ReadOnly = 0,
    ReadWrite = 2,
    Create = 2 | 64,
}

fn read(fd: ResourceID, bytes: &mut [u8]) -> usize {
    syscall!(READ, [fd, bytes.as_mut_ptr(), bytes.len()], [], 0, "read")
}

pub fn write(fd: ResourceID, bytes: &[u8]) {
    syscall_noreturn!(WRITE, [fd, bytes.as_ptr(), bytes.len()], [], "write");
}

fn close(fd: ResourceID) {
    syscall_noreturn!(CLOSE, [fd], [], "close");
}

#[repr(C)]
#[derive(Default)]
#[allow(dead_code)]
struct EpollEvent {
    events: u32,
    fd: ResourceID,
}

const EPOLLIN: u8 = 1;

pub struct EPoll {
    fd: ResourceID,
}

#[repr(usize)]
pub enum EPollAction {
    Add = 1,
    Remove = 2,
}

impl EPoll {
    pub fn new() -> Self {
        Self {
            fd: syscall!(EPOLL_CREATE1, [0], [], 0, "EPoll.new"),
        }
    }

    pub fn control(&self, action: EPollAction, fd: ResourceID) {
        let mut epoll_event = EpollEvent {
            events: EPOLLIN as u32,
            fd,
        };
        syscall_noreturn!(EPOLL_CTL, [self.fd, action, fd, &mut epoll_event as *const EpollEvent], [], "EPoll.control");
    }

    pub fn wait(&self) -> ResourceID {
        let mut events = [EpollEvent::default(); 1];
        loop {
            if syscall!(EPOLL_PWAIT, [self.fd, events.as_mut_ptr(), events.len(), -1i32, 0], [EINTR], 0, "EPoll.wait") > 0 {
                return events[0].fd;
            }
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct INotifyEvent {
    wd: i32,
    mask: u32,
    cookie: u32,
    len: u32,
}

const IN_MODIFY: u8 = 2;

pub struct INotify {
    fd: ResourceID,
}

impl INotify {
    pub fn new() -> Self {
        let fd = syscall!(INOTIFY_INIT1, [O_NONBLOCK], [], 0, "INotify.new");
        Self { fd }
    }

    pub fn add_file(&self, file: &FilePath) -> ResourceID {
        syscall!(INOTIFY_ADD_WATCH, [self.fd, file.as_str().as_bytes().as_ptr(), IN_MODIFY], [], 0, "INotify.add_file")
    }

    pub fn get_source_fd(&self) -> Option<ResourceID> {
        let mut event = INotifyEvent::default();
        let size = size_of::<INotifyEvent>();
        let count = syscall!(READ, [self.fd, &mut event as *mut INotifyEvent, size], [EAGAIN], 0, "INotify.get_target_fd");
        if count > 0 { Some(event.wd as ResourceID) } else { None }
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Time {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
struct TimerSpec {
    it_interval: Time,
    it_value: Time,
}

const CLOCK_MONOTONIC: u8 = 1;

pub struct TimerFD {
    fd: ResourceID,
}

impl TimerFD {
    pub fn new() -> Self {
        Self {
            fd: syscall!(TIMERFD_CREATE, [CLOCK_MONOTONIC, 0], [], 0, "TimerFD.new"),
        }
    }

    pub fn set(&self, duration: Duration) {
        let interval = Time {
            tv_sec: duration.as_secs() as i64,
            tv_nsec: duration.subsec_nanos() as i64,
        };
        let timer_spec = TimerSpec {
            it_interval: interval,
            it_value: interval,
        };
        syscall_noreturn!(TIMERFD_SETTIME, [self.fd, 0, &timer_spec as *const TimerSpec, 0], [], "TimerFD.set");
    }

    pub fn read_missed(&self) -> u64 {
        let mut expirations: u64 = 0;
        syscall_noreturn!(READ, [self.fd, &mut expirations as *mut u64, size_of::<u64>()], [], "TimerFD.read_missed");
        expirations
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

pub fn running_as_root() -> bool {
    syscall!(GETEUID, [], [], 0, "running_as_root") == 0
}

#[repr(C)]
#[derive(Default)]
#[allow(dead_code)]
struct SignalInfo {
    ssi_signo: u32,
    ssi_errno: i32,
    ssi_code: i32,
    ssi_pid: u32,
    ssi_uid: u32,
    ssi_fd: i32,
    ssi_tid: u32,
    ssi_band: u32,
    ssi_overrun: u32,
    ssi_trapno: u32,
    ssi_status: i32,
    ssi_int: i32,
    ssi_ptr: u64,
    ssi_utime: u64,
    ssi_stime: u64,
    ssi_addr: u64,
    ssi_addr_lsb: u16,
    _pad1: u16,
    ssi_syscall: i32,
    ssi_call_addr: u64,
    ssi_arch: u32,
    _pad2: [u8; 28],
}

const SIG_BLOCK: u8 = 0;
const SIGINT: u8 = 2;
const SIGTERM: u8 = 15;

pub struct Signal {
    fd: ResourceID,
}

impl Signal {
    pub fn init() -> Self {
        let mask = 0x4002u64;
        syscall_noreturn!(RT_SIGPROCMASK, [SIG_BLOCK, &mask as *const u64, 0, 8], [], "Signal.init");
        let fd = syscall!(SIGNALFD4, [-1i32, &mask as *const u64, 8, 0], [], 0, "Signal.init");
        Self { fd }
    }

    pub fn process(&self) -> bool {
        let mut signal_info = SignalInfo::default();
        let size = size_of::<SignalInfo>();
        syscall_noreturn!(READ, [self.fd, &mut signal_info as *mut SignalInfo, size], [], "Signal.process");
        !(signal_info.ssi_signo as u8 == SIGINT || signal_info.ssi_signo as u8 == SIGTERM)
    }

    pub fn get_fd(&self) -> ResourceID {
        self.fd
    }
}

pub fn exit(code: u8) {
    unsafe { syscall_nofail!(EXIT, code) };
}
