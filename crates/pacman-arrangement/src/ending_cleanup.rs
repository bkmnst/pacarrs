//! Ending controller cleanup (inferred), 0x98370/0x983b2/0x983da and
//! 0x9871c/0x98738. These entries retain D1 unchanged.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, global, tasks};
/// Skip/ready words for the ending scene.
const SKIP: u32 = 0x406f30;
/// Cursor/countdown and completed child count.
const TIMER: u32 = 74;
const COUNT: u32 = 76;
/// Linked object pointer, occupying geometry fields in this controller.
const OBJECT: u32 = 42;
pub const HANDLERS: &[Native] = &[
    Native::new(0x98370, wait),
    Native::new(0x983b2, fade),
    Native::new(0x983da, retire),
    Native::new(0x9871c, save_first),
    Native::new(0x98738, save_second),
];
/// Routine 0x98370: wait for all eleven children, then start the fade.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(SKIP) != 0 {
        retire(m, p, t);
        return;
    }
    if m.ram.w(t + COUNT) != 11 {
        return;
    }
    m.ram.set_l(t + 28, 0x983b2);
    m.ram.set_w(global(124), 0);
    m.ram.set_w(global(126), 1);
    for at in 0x406b04..0x406b10 {
        m.ram.set_b(at, 0);
    }
    m.ram.set_b(0x406b02, 200);
    m.ram.set_w(t + TIMER, 100);
    fade(m, p, t);
}
/// Routine 0x983b2: reduce the palette level, clear the linked object's local.
pub fn fade(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(SKIP) != 0 {
        retire(m, p, t);
        return;
    }
    m.ram.set_b(0x406b02, m.ram.b(0x406b02).saturating_sub(4));
    let next = m.ram.w(t + TIMER).wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next as i16 >= 0 {
        return;
    }
    m.ram.set_l(m.ram.l(t + OBJECT) + 42, 0);
    retire(m, p, t);
}
/// Routine 0x983da: free descendants before freeing the controller.
pub fn retire(m: &mut Machine, p: &Program, t: u32) {
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0x9871c: publish the first object's position/state before cleanup.
pub fn save_first(m: &mut Machine, p: &Program, t: u32) {
    save(m, p, t, 0x406efe);
}
/// Routine 0x98738: publish the second object's position/state before cleanup.
pub fn save_second(m: &mut Machine, p: &Program, t: u32) {
    save(m, p, t, 0x406f04);
}
/// Shared body of routines 0x9871c/0x98738.
fn save(m: &mut Machine, p: &Program, t: u32, destination: u32) {
    m.ram.set_l(destination, m.ram.l(t + 58));
    m.ram.set_w(destination + 4, m.ram.w(t + 62));
    retire(m, p, t);
}
