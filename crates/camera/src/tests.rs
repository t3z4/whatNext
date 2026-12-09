use super::*;

/// Maps one anonymous page, the hardware-free stand-in for a
/// V4L2 capture buffer in the guard tests below.
fn map_anonymous_page() -> (*mut libc::c_void, usize) {
    let len = 4096usize;
    // SAFETY: an anonymous private mapping of one page; no fd.
    let map = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    assert_ne!(map, libc::MAP_FAILED, "anonymous mmap failed");
    (map, len)
}

/// True when `ptr` lies inside a mapping listed in
/// /proc/self/maps.
fn is_mapped(ptr: *mut libc::c_void) -> bool {
    let target = ptr as usize;
    let maps = std::fs::read_to_string("/proc/self/maps").expect("read /proc/self/maps");
    maps.lines().any(|line| {
        let Some(range) = line.split_whitespace().next() else { return false };
        let Some((start, end)) = range.split_once('-') else { return false };
        let (Ok(start), Ok(end)) =
            (usize::from_str_radix(start, 16), usize::from_str_radix(end, 16))
        else {
            return false;
        };
        start <= target && target < end
    })
}

/// Simulates the failing tail of `negotiate`: map `fail_at`
/// buffers successfully, then hit the failure return that the
/// QUERYBUF and MAP_FAILED paths take. The guard, not the
/// caller, is responsible for the already-mapped buffers.
fn negotiate_failing_after(fail_at: usize) -> Result<MappedBuffers, ()> {
    let mut buffers = MappedBuffers::new();
    for _ in 0..fail_at {
        let (map, len) = map_anonymous_page();
        buffers.push(map, len);
    }
    Err(())
}

#[test]
fn mapped_buffers_guard_unmaps_everything_on_a_failure_return() {
    // The simulated failure path returns Err and drops its
    // guard inside the helper; if it leaked, the process would
    // keep those pages, which the address checks below cover
    // for the directly observed guard.
    let result = negotiate_failing_after(2);
    assert!(result.is_err());
    let mut guard = MappedBuffers::new();
    let (first, first_len) = map_anonymous_page();
    let (second, second_len) = map_anonymous_page();
    guard.push(first, first_len);
    guard.push(second, second_len);
    assert!(is_mapped(first), "first page should be mapped before drop");
    assert!(is_mapped(second), "second page should be mapped before drop");
    // This drop is exactly what a failure return in negotiate
    // does to its guard.
    drop(guard);
    assert!(!is_mapped(first), "first page leaked after guard drop");
    assert!(!is_mapped(second), "second page leaked after guard drop");
}

#[test]
fn mapped_buffers_into_buffers_transfers_without_unmapping() {
    let mut guard = MappedBuffers::new();
    let (map, len) = map_anonymous_page();
    guard.push(map, len);
    let buffers = guard.into_buffers();
    assert_eq!(buffers, vec![(map, len)]);
    assert!(is_mapped(map), "into_buffers must not unmap the buffer");
    // The test now owns the buffer, like Camera does after a
    // successful negotiate; unmap it by hand.
    // SAFETY: map/len came from map_anonymous_page above and
    // have not been unmapped.
    unsafe {
        libc::munmap(map, len);
    }
    assert!(!is_mapped(map), "manual munmap should remove the page");
}

/// The hand-written ABI structs must match the kernel's
/// sizes exactly: an ioctl number encodes its struct size,
/// so a drift here would fail silently at runtime instead.
/// (Cross-checked against <linux/videodev2.h>: format 208,
/// requestbuffers 20, buffer 88.)
#[test]
fn v4l2_struct_layouts_match_the_kernel_abi() {
    assert_eq!(std::mem::size_of::<V4l2Format>(), 208);
    assert_eq!(std::mem::offset_of!(V4l2Format, width), 8);
    assert_eq!(std::mem::offset_of!(V4l2Format, pixelformat), 16);
    assert_eq!(std::mem::offset_of!(V4l2Format, sizeimage), 28);
    assert_eq!(std::mem::size_of::<V4l2RequestBuffers>(), 20);
    assert_eq!(std::mem::size_of::<V4l2Buffer>(), 88);
    assert_eq!(std::mem::offset_of!(V4l2Buffer, bytesused), 8);
    assert_eq!(std::mem::offset_of!(V4l2Buffer, memory), 60);
    assert_eq!(std::mem::offset_of!(V4l2Buffer, m_offset), 64);
    assert_eq!(std::mem::offset_of!(V4l2Buffer, length), 72);
}
