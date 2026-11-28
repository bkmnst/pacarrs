//! The C core borrows the board for a single synchronous instruction.
#![allow(unsafe_code)]

use std::ffi::c_void;

use crate::Bus;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Registers {
    pub er: [u32; 8],
    pub pc: u32,
    pub ccr: u8,
}

#[derive(Debug)]
#[repr(C)]
pub(crate) struct Step {
    pub cycles: u32,
    pub error: u32,
    pub error_line: u32,
}

unsafe extern "C" {
    fn ncv2_h8_step(
        registers: &mut Registers,
        vector: u32,
        bus: *mut c_void,
        read: extern "C" fn(*mut c_void, u32, u32, u32, u32) -> u16,
        write: extern "C" fn(*mut c_void, u32, u32, u16, u32, u32),
    ) -> Step;
}

extern "C" fn read(bus: *mut c_void, address: u32, width: u32, pc: u32, cycles: u32) -> u16 {
    // SAFETY: step lends the bus to C until the synchronous call returns.
    unsafe { &mut *bus.cast::<Bus<'_>>() }.read(address, width, pc, cycles)
}

extern "C" fn write(bus: *mut c_void, address: u32, width: u32, data: u16, pc: u32, cycles: u32) {
    // SAFETY: the same loan as read. The callbacks run serially.
    unsafe { &mut *bus.cast::<Bus<'_>>() }.write(address, width, data, pc, cycles);
}

pub(crate) fn step(registers: &mut Registers, vector: u32, bus: &mut Bus<'_>) -> Step {
    // SAFETY: the C bridge uses the declared integer layout and does not save
    // the context pointer or invoke the callbacks outside this call.
    unsafe {
        ncv2_h8_step(
            registers,
            vector,
            std::ptr::from_mut(bus).cast(),
            read,
            write,
        )
    }
}
