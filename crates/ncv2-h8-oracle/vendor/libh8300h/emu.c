#include "logger.h"
#include "system.h"

#include <string.h>

#define H8_DEBUG_PRINT_FETCH 0
#define H8_DEBUG_PRINT_REGISTERS 0

#define H8_ERROR(a) \
{ \
  system->error_code = a; \
  system->error_line = __LINE__; \
}

#define H8_OP(a) void a(h8_system_t *system)
typedef void (*H8_OP_T)(h8_system_t*);

/** A macro to unroll opcodes that take a Rd in AL into 16 functions */
#define H8_UNROLL(op) \
  op(0, system->cpu.regs[0].byte.rh) \
  op(1, system->cpu.regs[1].byte.rh) \
  op(2, system->cpu.regs[2].byte.rh) \
  op(3, system->cpu.regs[3].byte.rh) \
  op(4, system->cpu.regs[4].byte.rh) \
  op(5, system->cpu.regs[5].byte.rh) \
  op(6, system->cpu.regs[6].byte.rh) \
  op(7, system->cpu.regs[7].byte.rh) \
  op(8, system->cpu.regs[0].byte.rl) \
  op(9, system->cpu.regs[1].byte.rl) \
  op(a, system->cpu.regs[2].byte.rl) \
  op(b, system->cpu.regs[3].byte.rl) \
  op(c, system->cpu.regs[4].byte.rl) \
  op(d, system->cpu.regs[5].byte.rl) \
  op(e, system->cpu.regs[6].byte.rl) \
  op(f, system->cpu.regs[7].byte.rl)

/**
 * Updates the zero and negative flags based on a given value, and sets
 * overflow flag to 0.
 */
void ccr_zn(h8_system_t *system, signed val)
{
  system->cpu.ccr.flags.z = val == 0;
  system->cpu.ccr.flags.n = val < 0;
  system->cpu.ccr.flags.v = 0;
}

void ccr_v(h8_system_t *system, signed a, signed b, signed c)
{
  system->cpu.ccr.flags.v = ((a >= 0 && b >= 0 && c < 0) ||
                            (a < 0 && b < 0 && c >= 0));
}

/**
 * =============================================================================
 * Assembly function implementations
 * =============================================================================
 */

#define H8_MOV_OP(name, type, hcbit) \
/** Moves a type from one location to another */ \
type mov_##name(h8_system_t *system, type dst, const type src) \
{ \
  H8_UNUSED(dst); \
  ccr_zn(system, src.i); \
  return src; \
}
H8_MOV_OP(b, h8_byte_t, 4)
H8_MOV_OP(w, h8_word_t, 12)
H8_MOV_OP(l, h8_long_t, 28)

#define H8_ADD_OP(name, type, hcbit) \
type add_##name(h8_system_t *system, type dst, const type src) \
{ \
  type result; \
  result.u = dst.u + src.u; \
  system->cpu.ccr.flags.c = result.u < dst.u; \
  ccr_zn(system, result.i); \
  ccr_v(system, dst.i, src.i, result.i); \
  system->cpu.ccr.flags.h = ((dst.u ^ src.u ^ result.u) & (1U << hcbit)) != 0; \
  return result; \
}
H8_ADD_OP(b, h8_byte_t, 4)
H8_ADD_OP(w, h8_word_t, 12)
H8_ADD_OP(l, h8_long_t, 28)

/** Add immediate without modifying status bits */
void adds_l(h8_system_t *system, h8_long_t *dst, const unsigned src)
{
  H8_UNUSED(system);
  dst->u = dst->u + src;
}

#define H8_SUB_OP(name, type, hcbit) \
type sub_##name(h8_system_t *system, type dst, const type src) \
{ \
  type result; \
  result.u = dst.u - src.u; \
  system->cpu.ccr.flags.c = src.u > dst.u; \
  ccr_zn(system, result.i); \
  system->cpu.ccr.flags.v = (dst.i < 0) != (src.i < 0) && \
    (dst.i < 0) != (result.i < 0); \
  system->cpu.ccr.flags.h = ((dst.u ^ src.u ^ result.u) & (1U << hcbit)) != 0; \
  return result; \
}
H8_SUB_OP(b, h8_byte_t, 4)
H8_SUB_OP(w, h8_word_t, 12)
H8_SUB_OP(l, h8_long_t, 28)

/** Subtract immediate without modifying status bits */
void subs_l(h8_system_t *system, h8_long_t *dst, const int src)
{
  H8_UNUSED(system);
  dst->u = dst->u - (unsigned)src;
}

static void daa_b(h8_system_t *system, h8_byte_t *dst)
{
  h8_u8 adjust = 0;
  h8_bool carry_out = 0;

  if ((dst->u & 0x0F) > 9 || system->cpu.ccr.flags.h)
    adjust |= 0x06;
  if (((dst->u & 0xF0) >> 4) > 9 || system->cpu.ccr.flags.c)
  {
    adjust |= 0x60;
    carry_out = 1;
  }
  dst->u += adjust;

  system->cpu.ccr.flags.c = carry_out;
  system->cpu.ccr.flags.h = ((adjust & 0x06) != 0);
  ccr_zn(system, dst->i);
}

static void extu_w(h8_system_t *system, h8_word_t *dst)
{
  dst->h.u = 0;
  system->cpu.ccr.flags.n = 0;
  system->cpu.ccr.flags.z = dst->u == 0;
  system->cpu.ccr.flags.v = 0;
}

static void extu_l(h8_system_t *system, h8_long_t *dst)
{
  dst->h.u = 0;
  system->cpu.ccr.flags.n = 0;
  system->cpu.ccr.flags.z = dst->u == 0;
  system->cpu.ccr.flags.v = 0;
}

static void exts_w(h8_system_t *system, h8_word_t *dst)
{
  if (dst->l.u & B10000000)
  {
    dst->h.u = 0xFF;
    system->cpu.ccr.flags.n = 1;
  }
  else
  {
    dst->h.u = 0x00;
    system->cpu.ccr.flags.n = 0;
  }
  system->cpu.ccr.flags.z = dst->u == 0;
  system->cpu.ccr.flags.v = 0;
}

static void exts_l(h8_system_t *system, h8_long_t *dst)
{
  if (dst->c.u & B10000000)
  {
    dst->h.u = 0xFFFF;
    system->cpu.ccr.flags.n = 1;
  }
  else
  {
    dst->h.u = 0x0000;
    system->cpu.ccr.flags.n = 0;
  }
  system->cpu.ccr.flags.z = dst->u == 0;
  system->cpu.ccr.flags.v = 0;
}

#define H8_ROTL_OP(name, type, carry) \
static void rotl_##name(h8_system_t *system, type *dst) \
{ \
  h8_bool msb = (dst->u & carry) ? 1 : 0; \
  dst->u <<= 1; \
  dst->u |= msb; \
  system->cpu.ccr.flags.c = msb; \
  ccr_zn(system, dst->i); \
}
H8_ROTL_OP(b, h8_byte_t, 0x80)
H8_ROTL_OP(w, h8_word_t, 0x8000)
H8_ROTL_OP(l, h8_long_t, 0x80000000)

#define H8_ROTR_OP(name, type, carry) \
static void rotr_##name(h8_system_t *system, type *dst) \
{ \
  unsigned lsb = (dst->u & 1) ? carry : 0; \
  system->cpu.ccr.flags.c = (dst->u & 1); \
  dst->u >>= 1; \
  dst->u |= lsb; \
  ccr_zn(system, dst->i); \
}
H8_ROTR_OP(b, h8_byte_t, 0x80)
H8_ROTR_OP(w, h8_word_t, 0x8000)
H8_ROTR_OP(l, h8_long_t, 0x80000000)

#define H8_ROTXL_OP(name, type, carry) \
static void rotxl_##name(h8_system_t *system, type *dst) \
{ \
  h8_bool msb = (dst->u & carry) ? 1 : 0; \
  dst->u <<= 1; \
  dst->u |= system->cpu.ccr.flags.c; \
  system->cpu.ccr.flags.c = msb; \
  ccr_zn(system, dst->i); \
}
H8_ROTXL_OP(b, h8_byte_t, 0x80)
H8_ROTXL_OP(w, h8_word_t, 0x8000)
H8_ROTXL_OP(l, h8_long_t, 0x80000000)

#define H8_ROTXR_OP(name, type, carry) \
static void rotxr_##name(h8_system_t *system, type *dst) \
{ \
  h8_bool lsb = (dst->u & 1); \
  dst->u >>= 1; \
  dst->u |= (system->cpu.ccr.flags.c ? carry : 0); \
  system->cpu.ccr.flags.c = lsb; \
  ccr_zn(system, dst->i); \
}
H8_ROTXR_OP(b, h8_byte_t, 0x80)
H8_ROTXR_OP(w, h8_word_t, 0x8000)
H8_ROTXR_OP(l, h8_long_t, 0x80000000)

#define H8_SHAL_OP(name, type, carry) \
static void shal_##name(h8_system_t *system, type *dst) \
{ \
  system->cpu.ccr.flags.c = (dst->u & carry) ? 1 : 0; \
  dst->u <<= 1; \
  ccr_zn(system, dst->i); \
  system->cpu.ccr.flags.v = system->cpu.ccr.flags.c ^ system->cpu.ccr.flags.n; \
}
H8_SHAL_OP(b, h8_byte_t, 0x80)
H8_SHAL_OP(w, h8_word_t, 0x8000)
H8_SHAL_OP(l, h8_long_t, 0x80000000)

#define H8_SHAR_OP(name, type, carry) \
static void shar_##name(h8_system_t *system, type *dst) \
{ \
  type sign; \
  sign.u = dst->u & carry; \
  system->cpu.ccr.flags.c = (dst->u & 1) ? 1 : 0; \
  dst->u >>= 1; \
  dst->u = sign.u | (dst->u & ~carry); \
  ccr_zn(system, dst->i); \
}
H8_SHAR_OP(b, h8_byte_t, 0x80)
H8_SHAR_OP(w, h8_word_t, 0x8000)
H8_SHAR_OP(l, h8_long_t, 0x80000000)

#define H8_SHL_OP(name, type, carry, direction, op) \
static void shl##direction##_##name(h8_system_t *system, type *dst) \
{ \
  system->cpu.ccr.flags.c = (dst->u & carry) ? 1 : 0; \
  dst->u op 1; \
  ccr_zn(system, dst->i); \
}
H8_SHL_OP(b, h8_byte_t, 0x80, l, <<=)
H8_SHL_OP(w, h8_word_t, 0x8000, l, <<=)
H8_SHL_OP(l, h8_long_t, 0x80000000, l, <<=)
H8_SHL_OP(b, h8_byte_t, 0x01, r, >>=)
H8_SHL_OP(w, h8_word_t, 0x0001, r, >>=)
H8_SHL_OP(l, h8_long_t, 0x00000001, r, >>=)

/**
 * Register IO functions
 */

#define H8_IO_DUMMY_IN H8_UNUSED(system); H8_UNUSED(byte);
/* A 300H bus access takes two states. The external bus is 16-bit;
 * long accesses are two word beats, and word addresses are aligned. */
static h8_byte_t h8_read_b(h8_system_t *system, unsigned address)
{
  h8_byte_t value;
  system->cycles += 2;
  value.u = (h8_u8)system->read(system->memory_context, address & 0xffffff, 1,
                                system->instruction_pc, system->cycles);
  return value;
}

static void h8_write_b(h8_system_t *system, unsigned address, h8_byte_t value)
{
  system->cycles += 2;
  system->write(system->memory_context, address & 0xffffff, 1, value.u,
                system->instruction_pc, system->cycles);
}

static h8_word_t h8_read_w(h8_system_t *system, unsigned address)
{
  h8_word_t value;
  system->cycles += 2;
  value.u = system->read(system->memory_context, address & 0xfffffe, 2,
                         system->instruction_pc, system->cycles);
  return value;
}

static void h8_write_w(h8_system_t *system, unsigned address, h8_word_t value)
{
  system->cycles += 2;
  system->write(system->memory_context, address & 0xfffffe, 2, value.u,
                system->instruction_pc, system->cycles);
}

static h8_long_t h8_read_l(h8_system_t *system, unsigned address)
{
  h8_long_t value;
  h8_u32 hi = h8_read_w(system, address).u;
  value.u = (hi << 16) | h8_read_w(system, address + 2).u;
  return value;
}

static void h8_write_l(h8_system_t *system, unsigned address, h8_long_t value)
{
  h8_word_t half;
  half.u = (h8_u16)(value.u >> 16);
  h8_write_w(system, address, half);
  half.u = (h8_u16)value.u;
  h8_write_w(system, address + 2, half);
}

/**
 * Returns a pointer to a direct register accessed as a byte.
 * reg immediate is a 3-bit register number and 1 bit to specify RL or RH.
 */
static h8_byte_t *rd_b(h8_system_t *system, unsigned reg)
{
  if (reg & 0x8)
    return &system->cpu.regs[reg & 0x7].byte.rl;
  else
    return &system->cpu.regs[reg & 0x7].byte.rh;
}

/**
 * Returns a pointer to a direct register accessed as a word.
 * reg immediate is a 3-bit register number and 1 bit to specify E or R.
 */
static h8_word_t *rd_w(h8_system_t *system, unsigned reg)
{
  if (reg & 0x8)
    return &system->cpu.regs[reg & 0x7].word.e;
  else
    return &system->cpu.regs[reg & 0x7].word.r;
}

/**
 * Returns a pointer to a direct register accessed as a long.
 */
static h8_long_t *rd_l(h8_system_t *system, unsigned reg)
{
  return &system->cpu.regs[reg & 0x7].er;
}

typedef unsigned h8_aptr;
#define H8_APTR_MASK 0x00FFFFFF

/** General register, accessed as an address */
static h8_aptr er(h8_system_t *system, unsigned ers)
{
  return rd_l(system, ers)->u & H8_APTR_MASK;
}

/** General register, accessed as an address with post-increment */
static h8_aptr erpi_b(h8_system_t *system, unsigned ers)
{
  h8_aptr temp = rd_l(system, ers)->u & H8_APTR_MASK;
  rd_l(system, ers)->u += 1;
  return temp;
}

/** General register, accessed as an address with post-increment */
static h8_aptr erpi_w(h8_system_t *system, unsigned ers)
{
  h8_aptr temp = rd_l(system, ers)->u & H8_APTR_MASK;
  rd_l(system, ers)->u += 2;
  return temp;
}

/** General register, accessed as an address with post-increment */
static h8_aptr erpi_l(h8_system_t *system, unsigned ers)
{
  h8_aptr temp = rd_l(system, ers)->u & H8_APTR_MASK;
  rd_l(system, ers)->u += 4;
  return temp;
}

/** General register, accessed as an address with pre-decrement */
static h8_aptr erpd_b(h8_system_t *system, unsigned ers)
{
  rd_l(system, ers)->u -= 1;
  return rd_l(system, ers)->u & H8_APTR_MASK;
}

static h8_aptr erpd_w(h8_system_t *system, unsigned ers)
{
  rd_l(system, ers)->u -= 2;
  return rd_l(system, ers)->u & H8_APTR_MASK;
}

static h8_aptr erpd_l(h8_system_t *system, unsigned ers)
{
  rd_l(system, ers)->u -= 4;
  return rd_l(system, ers)->u & H8_APTR_MASK;
}

/** General register, accessed as an address with 16-bit displacement */
static h8_aptr erd16(h8_system_t *system, unsigned ers, signed d)
{
  return (h8_aptr)((h8_s32)(rd_l(system, ers)->u) + d) & H8_APTR_MASK;
}

/** General register, accessed as an address with 24-bit displacement */
static h8_aptr erd24(h8_system_t *system, unsigned ers, signed d)
{
  return (h8_aptr)((h8_s32)(rd_l(system, ers)->u) + d) & H8_APTR_MASK;
}

/** 8-bit absolute address */
static h8_aptr aa8(const h8_byte_t aa)
{
  return 0xFFFF00 | aa.u;
}

/** 16-bit absolute address */
static h8_aptr aa16(const h8_word_t aa)
{
  return (aa.u & 0x8000) ? (0xFF0000 | aa.u) : aa.u;
}

/** 24-bit absolute address */
static h8_aptr aa24(const h8_long_t aa)
{
  return aa.u & H8_APTR_MASK;
}

#define H8_RS_RD(name, type) \
static void rs_rd_##name(h8_system_t *system, type rs, type *rd, \
                         type(*action)(h8_system_t*, type, const type)) \
{ \
  *rd = action(system, *rd, rs); \
}
H8_RS_RD(b, h8_byte_t)
H8_RS_RD(w, h8_word_t)
H8_RS_RD(l, h8_long_t)

#define H8_MS_RD(name, type) \
static void ms_rd_##name(h8_system_t *system, unsigned ms, type *rd, \
                         type(*action)(h8_system_t*, type, const type)) \
{ \
  type ms_val = h8_read_##name(system, ms); \
  *rd = action(system, *rd, ms_val); \
}
H8_MS_RD(b, h8_byte_t)
H8_MS_RD(w, h8_word_t)
H8_MS_RD(l, h8_long_t)

#define H8_RS_MD(name, type) \
static void rs_md_##name(h8_system_t *system, const type rs, unsigned md, \
                         type(*action)(h8_system_t*, type, const type)) \
{ \
  type md_val = action == mov_##name ? rs : h8_read_##name(system, md); \
  h8_write_##name(system, md, action(system, md_val, rs)); \
}
H8_RS_MD(b, h8_byte_t)
H8_RS_MD(w, h8_word_t)
H8_RS_MD(l, h8_long_t)

void addx(h8_system_t *system, h8_byte_t *dst, const h8_byte_t src)
{
  h8_byte_t result;

  result.i = dst->i + src.i + system->cpu.ccr.flags.c;
  system->cpu.ccr.flags.c = result.u < dst->u || (result.u == dst->u && system->cpu.ccr.flags.c);
  system->cpu.ccr.flags.v = ((dst->i >= 0 && src.i >= 0 && result.i < 0) ||
                            (dst->i < 0 && src.i < 0 && result.i >= 0));
  system->cpu.ccr.flags.n = result.i < 0;

  /* Retains its previous value when the result is
   * zero; otherwise cleared to 0 */
  if (result.u)
    system->cpu.ccr.flags.z = 0;

  system->cpu.ccr.flags.h = ((dst->u ^ src.u ^ result.u) & (1U << 4)) != 0;

  *dst = result;
}

void subx(h8_system_t *system, h8_byte_t *dst, const h8_byte_t src)
{
  h8_byte_t result;

  result.i = dst->i - src.i - system->cpu.ccr.flags.c;
  system->cpu.ccr.flags.c = dst->u < src.u || (dst->u == src.u && system->cpu.ccr.flags.c);
  system->cpu.ccr.flags.v = ((dst->i >= 0 && src.i < 0 && result.i < 0) ||
                            (dst->i < 0 && src.i >= 0 && result.i >= 0));
  system->cpu.ccr.flags.n = result.i < 0;

  /* Retains its previous value when the result is
   * zero; otherwise cleared to 0 */
  if (result.u)
    system->cpu.ccr.flags.z = 0;

  system->cpu.ccr.flags.h = ((dst->u ^ src.u ^ result.u) & (1U << 4)) != 0;

  *dst = result;
}

h8_word_t mulxu_b(h8_word_t dst, const h8_byte_t src)
{
  h8_word_t result;
  result.u = (h8_u32)src.u * dst.l.u;
  return result;
}

h8_long_t mulxu_w(h8_long_t dst, const h8_word_t src)
{
  h8_long_t result;
  result.u = (h8_u32)src.u * dst.l.u;
  return result;
}

h8_word_t mulxs_b(h8_system_t *system, h8_word_t dst, const h8_byte_t src)
{
  h8_word_t result;
  result.i = src.i * dst.l.i;
  ccr_zn(system, result.i);
  return result;
}

h8_long_t mulxs_w(h8_system_t *system, h8_long_t dst, const h8_word_t src)
{
  h8_long_t result;
  result.i = src.i * dst.l.i;
  ccr_zn(system, result.i);
  return result;
}

h8_word_t divxu_b(h8_system_t *system, h8_word_t top, h8_byte_t bottom)
{
  h8_word_t result = top;

  if (bottom.u != 0)
  {
    result.l.u = (h8_u8)(top.u / bottom.u);
    result.h.u = top.u % bottom.u;
  }
  system->cpu.ccr.flags.n = bottom.i < 0;
  system->cpu.ccr.flags.z = bottom.u == 0;

  return result;
}

h8_long_t divxu_w(h8_system_t *system, h8_long_t top, h8_word_t bottom)
{
  h8_long_t result = top;

  if (bottom.u != 0)
  {
    result.l.u = (h8_u16)(top.u / bottom.u);
    result.h.u = top.u % bottom.u;
  }
  system->cpu.ccr.flags.n = bottom.i < 0;
  system->cpu.ccr.flags.z = bottom.u == 0;

  return result;
}

h8_word_t divxs_b(h8_system_t *system, h8_word_t top, h8_byte_t bottom)
{
  h8_word_t result = {0};

  if (bottom.u != 0)
  {
    result.l.i = (h8_s8)(top.i / bottom.i);
    result.h.i = top.i % bottom.i;
  }
  system->cpu.ccr.flags.n = result.l.i < 0;
  system->cpu.ccr.flags.z = bottom.u == 0;

  return result;
}

h8_long_t divxs_w(h8_system_t *system, h8_long_t top, h8_word_t bottom)
{
  h8_long_t result = {0};

  if (bottom.u != 0)
  {
    result.l.i = (h8_s16)(top.i / bottom.i);
    result.h.i = top.i % bottom.i;
  }
  system->cpu.ccr.flags.n = result.l.i < 0;
  system->cpu.ccr.flags.z = bottom.u == 0;

  return result;
}

#define H8_AND_OP(name, type) \
type and_##name(h8_system_t *system, type dst, const type src) \
{ \
  dst.u &= src.u; \
  ccr_zn(system, dst.i); \
  return dst; \
}
H8_AND_OP(b, h8_byte_t)
H8_AND_OP(w, h8_word_t)
H8_AND_OP(l, h8_long_t)

#define H8_OR_OP(name, type) \
type or_##name(h8_system_t *system, type dst, const type src) \
{ \
  dst.u |= src.u; \
  ccr_zn(system, dst.i); \
  return dst; \
}
H8_OR_OP(b, h8_byte_t)
H8_OR_OP(w, h8_word_t)
H8_OR_OP(l, h8_long_t)

#define H8_XOR_OP(name, type) \
type xor_##name(h8_system_t *system, type dst, const type src) \
{ \
  dst.u ^= src.u; \
  ccr_zn(system, dst.i); \
  return dst; \
}
H8_XOR_OP(b, h8_byte_t)
H8_XOR_OP(w, h8_word_t)
H8_XOR_OP(l, h8_long_t)

#define H8_NOT_OP(name, type) \
void not_##name(h8_system_t *system, type *dst) \
{ \
  dst->u = ~dst->u; \
  ccr_zn(system, dst->i); \
}
H8_NOT_OP(b, h8_byte_t)
H8_NOT_OP(w, h8_word_t)
H8_NOT_OP(l, h8_long_t)

#define H8_NEG_OP(name, type) \
void neg_##name(h8_system_t *system, type *src) \
{ \
  src->i = 0 - src->i; \
  ccr_zn(system, src->i); \
  /** @todo CCR */ \
}
H8_NEG_OP(b, h8_byte_t)
H8_NEG_OP(w, h8_word_t)
H8_NEG_OP(l, h8_long_t)

static void incb(h8_system_t *system, h8_byte_t *rd)
{
  h8_byte_t one;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  one.u = 1;
  *rd = add_b(system, *rd, one);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

static void incw(h8_system_t *system, h8_word_t *rd, unsigned n)
{
  h8_word_t val;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  val.u = n;
  *rd = add_w(system, *rd, val);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

static void incl(h8_system_t *system, h8_long_t *rd, unsigned n)
{
  h8_long_t val;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  val.u = n;
  *rd = add_l(system, *rd, val);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

static void decb(h8_system_t *system, h8_byte_t *rd)
{
  h8_byte_t one;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  one.u = 1;
  *rd = sub_b(system, *rd, one);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

static void decw(h8_system_t *system, h8_word_t *rd, unsigned n)
{
  h8_word_t val;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  val.u = n;
  *rd = sub_w(system, *rd, val);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

static void decl(h8_system_t *system, h8_long_t *rd, unsigned n)
{
  h8_long_t val;
  h8_u8 prev_h = system->cpu.ccr.flags.h;
  h8_u8 prev_c = system->cpu.ccr.flags.c;
  val.u = n;
  *rd = sub_l(system, *rd, val);
  system->cpu.ccr.flags.h = prev_h;
  system->cpu.ccr.flags.c = prev_c;
}

/** @todo Hacky */
#define H8_CMP_OP(name, type) \
type cmp_##name(h8_system_t *system, type dst, const type src) \
{ \
  sub_##name(system, dst, src); \
  return dst; \
}
H8_CMP_OP(b, h8_byte_t)
H8_CMP_OP(w, h8_word_t)
H8_CMP_OP(l, h8_long_t)

/**
 * Sets a specified bit in a general register or memory operand to 1. The bit
 * number is specified by 3-bit immediate data or the lower three bits of a
 * general register.
 */
h8_byte_t bset(h8_system_t *system, h8_byte_t dst, const h8_byte_t src)
{
  H8_UNUSED(system);
  dst.u |= (1 << (src.u & B00000111));
  return dst;
}

/**
 * Clears a specified bit in a general register or memory operand to 0. The
 * bit number is specified by 3-bit immediate data or the lower three bits of
 * a general register.
 */
h8_byte_t bclr(h8_system_t *system, h8_byte_t dst, const h8_byte_t src)
{
  H8_UNUSED(system);
  dst.u &= ~(1 << (src.u & B00000111));
  return dst;
}

/**
 * Inverts a specified bit in a general register or memory operand. The bit
 * number is specified by 3-bit immediate data or the lower three bits of a
 * general register.
 */
h8_byte_t bnot(h8_system_t *system, h8_byte_t dst, const h8_byte_t src)
{
  H8_UNUSED(system);
  dst.u ^= (1 << (src.u & B00000111));
  return dst;
}

void btst(h8_system_t *system, h8_byte_t *dst, unsigned src)
{
#if H8_SAFETY
  if (src > B0111)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Bad BTST parameter - %02X at %04X",
           src, system->cpu.pc - 2);
  }
#endif
  system->cpu.ccr.flags.z = dst->u & (1 << (src & B00000111)) ? 0 : 1;
}

h8_byte_t bst(h8_system_t *system, h8_byte_t dst, const h8_byte_t src)
{
#if H8_SAFETY
  if (src.u > B0111)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Bad BST parameter - %02X at %04X",
           src.u, system->cpu.pc - 2);
  }
#endif
  dst.u &= ~(1 << src.u);
  dst.u |= (system->cpu.ccr.flags.c << (src.u));
  return dst;
}

h8_byte_t bist(h8_system_t *system, h8_byte_t dst, const h8_byte_t src)
{
#if H8_SAFETY
  if (src.u > B0111)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Bad BIST parameter - %02X at %04X",
           src.u, system->cpu.pc - 2);
  }
#endif
  dst.u &= ~(1 << src.u);
  dst.u |= ((!system->cpu.ccr.flags.c) << src.u);
  return dst;
}

void bld(h8_system_t *system, h8_byte_t val, unsigned bit)
{
#if H8_SAFETY
  if (bit > B0111)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Bad BLD parameter - %02X at %04X",
           bit, system->cpu.pc - 2);
  }
#endif
  system->cpu.ccr.flags.c = val.u & (1 << (bit & B00000111)) ? 1 : 0;
}

void bild(h8_system_t *system, h8_byte_t val, unsigned bit)
{
#if H8_SAFETY
  if (bit > B0111)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Bad BILD parameter - %02X at %04X",
           bit, system->cpu.pc - 2);
  }
#endif
  system->cpu.ccr.flags.c = val.u & (1 << (bit & B00000111)) ? 0 : 1;
}

void bsr(h8_system_t *system, signed offset)
{
#if H8_SAFETY
  if (offset > 0x7fff || offset < -0x7fff)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    return;
  }
  else
  {
#endif
    h8_long_t sp;

    sp.u = system->cpu.pc & 0xFFFFFF;
    system->cpu.regs[7].er.u -= 4;
    h8_write_l(system, system->cpu.regs[7].er.u, sp);
    system->cpu.pc += offset;
#if H8_SAFETY
  }
#endif
}

/**
 * Reads a 2-byte big-endian value from the address referenced by PC to the
 * data bus, then increments PC by 2.
 */
void h8_fetch(h8_system_t *system)
{
  system->dbus.bits = h8_read_w(system, system->cpu.pc);
  system->cpu.pc += 2;
#if H8_DEBUG_PRINT_FETCH
  printf("%02X %02X ", system->dbus.a.u, system->dbus.b.u);
#endif
}

/**
 * =============================================================================
 * Opcode decoding implementations
 * =============================================================================
 */

H8_OP(op00)
{
  /** NOP */
  (void)system;
}

/** @todo Nasty code */
H8_OP(op01)
{
  switch (system->dbus.b.u)
  {
  case 0x00:
    h8_fetch(system);
    switch (system->dbus.a.u)
    {
    case 0x69:
      if (system->dbus.bh & B1000)
        /** MOV.L ERs, @ERd */
        rs_md_l(system, *rd_l(system, system->dbus.bl), er(system, system->dbus.bh), mov_l);
      else
        /** MOV.L @ERs, ERd */
        ms_rd_l(system, er(system, system->dbus.bh), rd_l(system, system->dbus.bl), mov_l);
      break;
    case 0x6B:
    {
      switch (system->dbus.bh)
      {
      case 0x0:
      {
        /** MOV.L @aa:16, ERd */
        h8_u8 erd = system->dbus.bl;

        h8_fetch(system);
        ms_rd_l(system, aa16(system->dbus.bits), rd_l(system, erd), mov_l);
        break;
      }
      case 0x2:
        H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
        break;
      case 0x8:
      {
        h8_u8 ers = system->dbus.bl;

        h8_fetch(system);
        if (!ers)
          /** MOV.L ERs, @aa:16 */
          rs_md_l(system, *rd_l(system, ers), system->dbus.bits.u, mov_l);
        else
        {
          /** STC.W CCR, @aa:16 */
          h8_word_t w;
          w.u = system->cpu.ccr.raw.u;
          h8_write_w(system, system->dbus.bits.u, w);
        }
        break;
      }
      case 0xA:
        H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
        break;
      default:
        H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
      }
      break;
    }
    case 0x6D:
      system->cycles += 2;
      if (system->dbus.bh & B1000)
        /** MOV.L ERs, @-ERd */
        rs_md_l(system, *rd_l(system, system->dbus.bl), erpd_l(system, system->dbus.bh), mov_l);
      else
        /** MOV.L @ERs+, ERd */
        ms_rd_l(system, erpi_l(system, system->dbus.bh), rd_l(system, system->dbus.bl), mov_l);
      break;
    case 0x6F:
    {
      h8_byte_t sd = system->dbus.b;

      h8_fetch(system);
      if (sd.h & B1000)
        /** MOV.L ERs, @(d:16, ERd) */
        rs_md_l(system, *rd_l(system, sd.l), erd16(system, sd.h, system->dbus.bits.i), mov_l);
      else
        /** MOV.L @(d:16, ERs), ERd */
        ms_rd_l(system, erd16(system, sd.h, system->dbus.bits.i), rd_l(system, sd.l), mov_l);
      break;
    }
    case 0x78:
      H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
    break;
  case 0x40:
    /** @todo STC.W / LDC.W stuff */
    h8_fetch(system);
    switch (system->dbus.a.u)
    {
    case 0x69:
      if (system->dbus.bh & B1000)
        /** STC.W CCR, @ERd */
        h8_write_b(system, rd_w(system, system->dbus.bl)->u, system->cpu.ccr.raw);
      else
        /** LDC.W @ERs, CCR */
        system->cpu.ccr.raw = h8_read_b(system, rd_w(system, system->dbus.bl)->u);
      break;
    default:
      H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
    }
    break;
  case 0x80:
    /** SLEEP */
    /** @todo make this actually do something */
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
    break;
  case 0xC0:
    h8_fetch(system);
    switch (system->dbus.a.u)
    {
    case 0x50:
      /** MULXS.B Rs, Rd */
      *rd_w(system, system->dbus.bl) = mulxs_b(system, *rd_w(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
      break;
    case 0x52:
      /** MULXS.W Rs, ERd */
      *rd_l(system, system->dbus.bl) = mulxs_w(system, *rd_l(system, system->dbus.bl), *rd_w(system, system->dbus.bh));
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
    break;
  case 0xD0:
    h8_fetch(system);
    switch (system->dbus.a.u)
    {
    case 0x51:
      /** DIVXS.B Rs, Rd */
      *rd_w(system, system->dbus.bl) = divxs_b(system, *rd_w(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
      break;
    case 0x53:
      /** DIVXS.W Rs, ERd */
      *rd_l(system, system->dbus.bl) = divxs_w(system, *rd_l(system, system->dbus.bl), *rd_w(system, system->dbus.bh));
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
    break;
  case 0xF0:
    h8_fetch(system);
    if (system->dbus.a.u == 0x65)
      /** XOR.L ERs, ERd */
      rs_rd_l(system, *rd_l(system, system->dbus.bh), rd_l(system, system->dbus.bl), xor_l);
    else
      H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op02)
{
  /** STC CCR, Rd */
  *rd_b(system, system->dbus.bl) = system->cpu.ccr.raw;
}

H8_OP(op03)
{
  /** LDC Rs, CCR */
  system->cpu.ccr.raw = *rd_b(system, system->dbus.bl);
}

H8_OP(op04)
{
  /** ORC #xx:8, CCR */
  system->cpu.ccr.raw.u |= system->dbus.b.u;
}

H8_OP(op05)
{
  /** XORC #xx:8, CCR */
  system->cpu.ccr.raw.u ^= system->dbus.b.u;
}

H8_OP(op06)
{
  /** ANDC #xx:8, CCR */
  system->cpu.ccr.raw.u &= system->dbus.b.u;
}

H8_OP(op07)
{
  /** LDC #xx:8, CCR */
  system->cpu.ccr.raw = system->dbus.b;
}

H8_OP(op08)
{
  /** ADD.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), add_b);
}

H8_OP(op09)
{
  /** ADD.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), add_w);
}

H8_OP(op0a)
{
  if (system->dbus.bh == 0x00)
  {
    /** INC.B Rd */
    incb(system, rd_b(system, system->dbus.bl));
  }
  else if (system->dbus.bh & B1000)
    /** ADD.L ERs, ERd */
    rs_rd_l(system, *rd_l(system, system->dbus.bh), rd_l(system, system->dbus.bl), add_l);
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op0b)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** @todo Verify ADDS.L #1, ERd */
    adds_l(system, rd_l(system, system->dbus.bl), 1);
    break;
  case 0x5:
    /** INC.W #1, Rd */
    incw(system, rd_w(system, system->dbus.bl), 1);
    break;
  case 0x7:
    /** INC.L #1, ERd */
    incl(system, rd_l(system, system->dbus.bl), 1);
    break;
  case 0x8:
    /** @todo Verify ADDS.L #2, ERd */
    adds_l(system, rd_l(system, system->dbus.bl), 2);
    break;
  case 0x9:
    /** @todo Verify ADDS.L #4, ERd */
    adds_l(system, rd_l(system, system->dbus.bl), 4);
    break;
  case 0xD:
    /** INC.W #2, Rd */
    incw(system, rd_w(system, system->dbus.bl), 2);
    break;
  case 0xF:
    /** INC.L #2, ERd */
    incl(system, rd_l(system, system->dbus.bl), 2);
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op0c)
{
  /** MOV.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), mov_b);
}

H8_OP(op0d)
{
  /** MOV.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), mov_w);
}

H8_OP(op0e)
{
  /** ADDX.B Rs, Rd */
  addx(system, rd_b(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
}

H8_OP(op0f)
{
  if (system->dbus.bh == 0x0)
    /** DAA.B Rd */
    daa_b(system, rd_b(system, system->dbus.bl));
  else if (system->dbus.bh & B1000)
    /** MOV.L ERs, ERd */
    rs_rd_l(system, *rd_l(system, system->dbus.bh), rd_l(system, system->dbus.bl), mov_l);
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op10)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** SHLL.B Rd */
    shll_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x1:
    /** SHLL.W Rd */
    shll_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x3:
    /** SHLL.L ERd */
    shll_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x8:
    /** SHAL.B Rd */
    shal_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x9:
    /** SHAL.W Rd */
    shal_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xB:
    /** SHAL.L ERd */
    shal_l(system, rd_l(system, system->dbus.bl));
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op11)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** SHLR.B Rd */
    shlr_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x1:
    /** SHLR.W Rd */
    shlr_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x3:
    /** SHLR.L ERd */
    shlr_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x8:
    /** SHAR.B Rd */
    shar_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x9:
    /** SHAR.W Rd */
    shar_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xB:
    /** SHAR.L ERd */
    shar_l(system, rd_l(system, system->dbus.bl));
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op12)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** ROTXL.B Rd */
    rotxl_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x1:
    /** ROTXL.W Rd */
    rotxl_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x3:
    /** ROTXL.L ERd */
    rotxl_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x8:
    /** ROTL.B Rd */
    rotl_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x9:
    /** ROTL.W Rd */
    rotl_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xB:
    /** ROTL.L ERd */
    rotl_l(system, rd_l(system, system->dbus.bl));
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op13)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** ROTXR.B Rd */
    rotxr_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x1:
    /** ROTXR.W Rd */
    rotxr_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x3:
    /** ROTXR.L ERd */
    rotxr_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x8:
    /** ROTR.B Rd */
    rotr_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x9:
    /** ROTR.W Rd */
    rotr_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xB:
    /** ROTR.L ERd */
    rotr_l(system, rd_l(system, system->dbus.bl));
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op14)
{
  /** OR.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), or_b);
}

H8_OP(op15)
{
  /** XOR.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), xor_b);
}

H8_OP(op16)
{
  /** AND.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), and_b);
}

H8_OP(op17)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** NOT.B Rd */
    not_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x1:
    /** NOT.W Rd */
    not_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x3:
    /** NOT.L ERd */
    not_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x5:
    /** EXTU.W Rd */
    extu_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0x7:
    /** EXTU.L ERd */
    extu_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0x8:
    /** NEG.B Rd */
    neg_b(system, rd_b(system, system->dbus.bl));
    break;
  case 0x9:
    /** NEG.W Rd */
    neg_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xB:
    /** NEG.L ERd */
    neg_l(system, rd_l(system, system->dbus.bl));
    break;
  case 0xD:
    /** EXTS.W Rd */
    exts_w(system, rd_w(system, system->dbus.bl));
    break;
  case 0xF:
    /** EXTS.L ERd */
    exts_l(system, rd_l(system, system->dbus.bl));
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op18)
{
  /** SUB.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), sub_b);
}

H8_OP(op19)
{
  /** SUB.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), sub_w);
}

H8_OP(op1a)
{
  if (system->dbus.bh == 0x00)
  {
    /** DEC.B Rd */
    decb(system, rd_b(system, system->dbus.bl));
  }
  else if (system->dbus.bh & B1000)
    /** SUB.L ERs, ERd */
    rs_rd_l(system, *rd_l(system, system->dbus.bh), rd_l(system, system->dbus.bl), sub_l);
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op1b)
{
  switch (system->dbus.bh)
  {
  case 0x0:
    /** SUBS.L #1, ERd */
    subs_l(system, rd_l(system, system->dbus.bl), 1);
    break;
  case 0x5:
    /** DEC.W #1, Rd */
    decw(system, rd_w(system, system->dbus.bl), 1);
    break;
  case 0x7:
    /** DEC.L #1, ERd */
    decl(system, rd_l(system, system->dbus.bl), 1);
    break;
  case 0x8:
    /** SUBS.L #2, ERd */
    subs_l(system, rd_l(system, system->dbus.bl), 2);
    break;
  case 0x9:
    /** SUBS.L #4, ERd */
    subs_l(system, rd_l(system, system->dbus.bl), 4);
    break;
  case 0xD:
    /** DEC.W #2, Rd */
    decw(system, rd_w(system, system->dbus.bl), 2);
    break;
  case 0xF:
    /** DEC.L #2, ERd */
    decl(system, rd_l(system, system->dbus.bl), 2);
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op1c)
{
  /** CMP.B Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh),
          rd_b(system, system->dbus.bl), cmp_b);
}

H8_OP(op1d)
{
  /** CMP.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh),
          rd_w(system, system->dbus.bl), cmp_w);
}

H8_OP(op1e)
{
  /** SUBX Rs, Rd */
  subx(system, rd_b(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
}

H8_OP(op1f)
{
  if (system->dbus.bh == 0x0)
    /** @todo DAS.B Rd */
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
  else if (system->dbus.bh & B1000)
    /** CMP.L ERs, ERd */
    rs_rd_l(system, *rd_l(system, system->dbus.bh),
            rd_l(system, system->dbus.bl), cmp_l);
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

#define OP2X(al, reg) \
void op2##al(h8_system_t *system) \
{ \
  /** MOV.B @aa:8, Rd */ \
  ms_rd_b(system, aa8(system->dbus.b), &reg, mov_b); \
}
H8_UNROLL(OP2X)

#define OP3X(al, reg) \
void op3##al(h8_system_t *system) \
{ \
  /** MOV.B Rs, @aa:8 */ \
  rs_md_b(system, reg, aa8(system->dbus.b), mov_b); \
}
H8_UNROLL(OP3X)

H8_OP(op40)
{
  /** BRA d:8 */
  system->cpu.pc += system->dbus.b.i;
}

H8_OP(op41)
{
  /** BRN d:8 */
  (void)system;
}

H8_OP(op42)
{
  /** BHI d:8 */
  if (!(system->cpu.ccr.flags.c || system->cpu.ccr.flags.z))
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op43)
{
  /** BLS d:8 */
  if (system->cpu.ccr.flags.c || system->cpu.ccr.flags.z)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op44)
{
  /** BCC d:8 */
  if (!system->cpu.ccr.flags.c)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op45)
{
  /** BCS d:8 */
  if (system->cpu.ccr.flags.c)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op46)
{
  /** BNE d:8 */
  if (!system->cpu.ccr.flags.z)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op47)
{
  /** BEQ d:8 */
  if (system->cpu.ccr.flags.z)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op48)
{
  /** BVC d:8 */
  if (!system->cpu.ccr.flags.v)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op49)
{
  /** BVS d:8 */
  if (system->cpu.ccr.flags.v)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4a)
{
  /** BPL d:8 */
  if (!system->cpu.ccr.flags.n)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4b)
{
  /** BMI d:8 */
  if (system->cpu.ccr.flags.n)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4c)
{
  /** BGE d:8 */
  if (!(system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v))
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4d)
{
  /** BLT d:8 */
  if (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v)
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4e)
{
  /** BGT d:8 */
  if (!(system->cpu.ccr.flags.z || (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v)))
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op4f)
{
  /** BLE d:8 */
  if (system->cpu.ccr.flags.z || (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v))
    system->cpu.pc += system->dbus.b.i;
}

H8_OP(op50)
{
  /** MULXU.B Rs, Rd */
  *rd_w(system, system->dbus.bl) = mulxu_b(*rd_w(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
}

H8_OP(op51)
{
  /** DIVXU.B Rs, Rd */
  *rd_w(system, system->dbus.bl) = divxu_b(system, *rd_w(system, system->dbus.bl), *rd_b(system, system->dbus.bh));
}

H8_OP(op52)
{
  /** MULXU.W Rs, ERd */
  if (system->dbus.bl & B1000)
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  else
    *rd_l(system, system->dbus.bl) = mulxu_w(*rd_l(system, system->dbus.bl), *rd_w(system, system->dbus.bh));
}

H8_OP(op53)
{
  /** DIVXU.W Rs, ERd */
  *rd_l(system, system->dbus.bl) = divxu_w(system, *rd_l(system, system->dbus.bl), *rd_w(system, system->dbus.bh));
}

H8_OP(op54)
{
  /** RTS */
  if (system->dbus.b.u == 0x70)
  {
    system->cpu.pc = h8_read_l(system, system->cpu.regs[7].er.u).u & 0xFFFFFF;
    system->cpu.regs[7].er.u += 4;
  }
  else
    /** @todo What does this do on HW? objdump says it's invalid */
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op56)
{
  /** RTE */
  if (system->dbus.b.u == 0x70)
  {
    h8_long_t frame = h8_read_l(system, system->cpu.regs[7].er.u);
    system->cpu.ccr.raw.u = frame.a.u;
    system->cpu.pc = frame.u & 0xFFFFFF;
    system->cpu.regs[7].er.u += 4;
  }
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op55)
{
  /** BSR d:8 */
  bsr(system, system->dbus.b.i);
}

H8_OP(op58)
{
  h8_u8 condition = system->dbus.bh;

  h8_fetch(system);
  switch (condition)
  {
  case 0x0:
    /** BRA d:16 */
    system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x1:
    /** BRN d:16 (Branch Never, just skip) */
    break;
  case 0x2:
    /** BHI d:16 */
    if (!(system->cpu.ccr.flags.c || system->cpu.ccr.flags.z))
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x3:
    /** BLS d:16 */
    if (system->cpu.ccr.flags.c || system->cpu.ccr.flags.z)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x4:
    /** BCC (BHS) d:16 */
    if (!system->cpu.ccr.flags.c)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x5:
    /** BCS (BLO) d:16 */
    if (system->cpu.ccr.flags.c)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x6:
    /** BNE d:16 */
    if (!system->cpu.ccr.flags.z)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x7:
    /** BEQ d:16 */
    if (system->cpu.ccr.flags.z)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x8:
    /** BVC d:16 */
    if (!system->cpu.ccr.flags.v)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0x9:
    /** BVS d:16 */
    if (system->cpu.ccr.flags.v)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xA:
    /** BPL d:16 */
    if (!system->cpu.ccr.flags.n)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xB:
    /** BMI d:16 */
    if (system->cpu.ccr.flags.n)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xC:
    /** BGE d:16 */
    if (!(system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v))
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xD:
    /** BLT d:16 */
    if (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v)
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xE:
    /** BGT d:16 */
    if (!(system->cpu.ccr.flags.z || (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v)))
      system->cpu.pc += system->dbus.bits.i;
    break;
  case 0xF:
    /** BLE d:16 */
    if (system->cpu.ccr.flags.z || (system->cpu.ccr.flags.n ^ system->cpu.ccr.flags.v))
      system->cpu.pc += system->dbus.bits.i;
    break;
  default:
    H8_ERROR(H8_DEBUG_UNREACHABLE_CODE)
  }
}


H8_OP(op59)
{
  /** JMP @ERs */
  system->cpu.pc = aa24(*rd_l(system, system->dbus.bh));
}

H8_OP(op5a)
{
  /** JMP @aa:24 */
  h8_long_t addr = {0};

  addr.b = system->dbus.b;
  h8_fetch(system);
  addr.l = system->dbus.bits;
  system->cpu.pc = aa24(addr);
}

H8_OP(op5b)
{
  /** JMP @aa:8 */
  system->cpu.pc = aa8(system->dbus.b);
}

H8_OP(op5c)
{
  /** BSR d:16 */
  h8_fetch(system);
  bsr(system, system->dbus.bits.i);
}

H8_OP(op5d)
{
  /** JSR @ERn */
  h8_long_t sp;

  sp.u = system->cpu.pc & 0xFFFFFF;
  system->cpu.regs[7].er.u -= 4;
  h8_write_l(system, system->cpu.regs[7].er.u, sp);
  system->cpu.pc = rd_l(system, system->dbus.bh)->u & 0xFFFFFF;
}

H8_OP(op5e)
{
  /** JSR @aa:24 */
  h8_long_t sp;
  h8_byte_t high = system->dbus.b;

  h8_fetch(system);
  sp.u = system->cpu.pc & 0xFFFFFF;
  system->cpu.regs[7].er.u -= 4;
  h8_write_l(system, system->cpu.regs[7].er.u, sp);
  system->cpu.pc = ((h8_u32)high.u << 16) | system->dbus.bits.u;
}

H8_OP(op60)
{
  /** BSET Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), bset);
}

H8_OP(op61)
{
  /** BNOT Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), bnot);
}

H8_OP(op62)
{
  /** BCLR Rs, Rd */
  rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), bclr);
}

H8_OP(op63)
{
  /** BTST Rs, Rd */
  btst(system, rd_b(system, system->dbus.bl), rd_b(system, system->dbus.bh)->u);
}

H8_OP(op64)
{
  /** OR.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), or_w);
}

H8_OP(op65)
{
  /** XOR.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), xor_w);
}

H8_OP(op66)
{
  /** AND.W Rs, Rd */
  rs_rd_w(system, *rd_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), and_w);
}

H8_OP(op67)
{
  if (system->dbus.b.u & 0x80)
    rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), bist);
  else
    rs_rd_b(system, *rd_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), bst);
}

H8_OP(op68)
{
  if (system->dbus.bh & B1000)
    /** MOV.B Rs, @ERd */
    rs_md_b(system, *rd_b(system, system->dbus.bl), er(system, system->dbus.bh), mov_b);
  else
    /** MOV.B @ERs, Rd */
    ms_rd_b(system, er(system, system->dbus.bh), rd_b(system, system->dbus.bl), mov_b);
}

H8_OP(op69)
{
  if (system->dbus.bh & B1000)
    /** MOV.W Rs, @ERd */
    rs_md_w(system, *rd_w(system, system->dbus.bl), er(system, system->dbus.bh), mov_w);
  else
    /** MOV.W @ERs, Rd */
    ms_rd_w(system, er(system, system->dbus.bh), rd_w(system, system->dbus.bl), mov_w);
}

H8_OP(op6a)
{
  h8_word_t func = system->dbus.bits;
  h8_word_t address_high;

  h8_fetch(system);
  switch (func.l.h)
  {
  case 0x0:
    /** MOV.B @aa:16, Rd */
    ms_rd_b(system, aa16(system->dbus.bits), rd_b(system, func.l.l), mov_b);
    break;
  case 0x2:
    /** MOV.B @aa:24, Rd */
    address_high = system->dbus.bits;
    h8_fetch(system);
    ms_rd_b(system, ((h8_u32)address_high.u << 16) | system->dbus.bits.u,
            rd_b(system, func.l.l), mov_b);
    break;
  case 0x4:
    /** MOVFPE @aa:16, Rd */
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
    break;
  case 0x8:
    /** MOV.B Rs, @aa:16 */
    rs_md_b(system, *rd_b(system, func.l.l), aa16(system->dbus.bits), mov_b);
    break;
  case 0xA:
    /** MOV.B Rs, @aa:24 */
    address_high = system->dbus.bits;
    h8_fetch(system);
    rs_md_b(system, *rd_b(system, func.l.l),
            ((h8_u32)address_high.u << 16) | system->dbus.bits.u, mov_b);
    break;
  case 0xC:
    /** MOVFPE Rs, @aa:16 */
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op6b)
{
  h8_word_t func = system->dbus.bits;
  h8_word_t address_high;

  h8_fetch(system);
  switch (func.l.h)
  {
  case 0x0:
    /** MOV.W @aa:16, Rd */
    ms_rd_w(system, aa16(system->dbus.bits), rd_w(system, func.l.l), mov_w);
    break;
  case 0x2:
    /** MOV.W @aa:24, Rd */
    address_high = system->dbus.bits;
    h8_fetch(system);
    ms_rd_w(system, ((h8_u32)address_high.u << 16) | system->dbus.bits.u,
            rd_w(system, func.l.l), mov_w);
    break;
  case 0x8:
    /** MOV.W Rs, @aa:16 */
    rs_md_w(system, *rd_w(system, func.l.l), aa16(system->dbus.bits), mov_w);
    break;
  case 0xA:
    /** MOV.W Rs, @aa:24 */
    address_high = system->dbus.bits;
    h8_fetch(system);
    rs_md_w(system, *rd_w(system, func.l.l),
            ((h8_u32)address_high.u << 16) | system->dbus.bits.u, mov_w);
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op6c)
{
  system->cycles += 2;
  if (system->dbus.bh & B1000)
    /** MOV.B Rs, @-ERd */
    rs_md_b(system, *rd_b(system, system->dbus.bl), erpd_b(system, system->dbus.bh), mov_b);
  else
    /** MOV.B @ERs+, Rd */
    ms_rd_b(system, erpi_b(system, system->dbus.bh), rd_b(system, system->dbus.bl), mov_b);
}

H8_OP(op6d)
{
  system->cycles += 2;
  if (system->dbus.bh & B1000)
    /** MOV.W Rs, @-ERd */
    rs_md_w(system, *rd_w(system, system->dbus.bl), erpd_w(system, system->dbus.bh), mov_w);
  else
    /** MOV.W @ERs+, Rd */
    ms_rd_w(system, erpi_w(system, system->dbus.bh), rd_w(system, system->dbus.bl), mov_w);
}

H8_OP(op6e)
{
  h8_instruction_t func = system->dbus;

  h8_fetch(system);
  if (func.bh & B1000)
    /** MOV.B Rs, @(d:16, ERd) */
    rs_md_b(system, *rd_b(system, func.bl), erd16(system, func.bh, system->dbus.bits.i), mov_b);
  else
    /** MOV.B @(d:16, ERs), Rd */
    ms_rd_b(system, erd16(system, func.bh, system->dbus.bits.i), rd_b(system, func.bl), mov_b);
}

H8_OP(op6f)
{
  h8_instruction_t func = system->dbus;

  h8_fetch(system);
  if (func.bh & B1000)
    /** MOV.W Rs, @(d:16, ERd) */
    rs_md_w(system, *rd_w(system, func.bl), erd16(system, func.bh, system->dbus.bits.i), mov_w);
  else
    /** MOV.W @(d:16, ERs), Rd */
    ms_rd_w(system, erd16(system, func.bh, system->dbus.bits.i), rd_w(system, func.bl), mov_w);
}

H8_OP(op70)
{
  /** BSET #xx:3, Rd */
  h8_byte_t immediate;

  immediate.u = system->dbus.bh;
  rs_rd_b(system, immediate, rd_b(system, system->dbus.bl), bset);
}

H8_OP(op71)
{
  /** BNOT #xx:3, Rd */
  h8_byte_t immediate;

  immediate.u = system->dbus.bh;
  rs_rd_b(system, immediate, rd_b(system, system->dbus.bl), bnot);
}

H8_OP(op72)
{
  /** BCLR #xx:3, Rd */
  h8_byte_t immediate;

  immediate.u = system->dbus.bh;
  rs_rd_b(system, immediate, rd_b(system, system->dbus.bl), bclr);
}

H8_OP(op73)
{
  /** BTST #xx:3, Rd */
  btst(system, rd_b(system, system->dbus.bl), system->dbus.bh);
}

H8_OP(op77)
{
  if (system->dbus.bh & B1000)
    /** BILD #xx:3, Rd */
    bild(system, *rd_b(system, system->dbus.bl), system->dbus.bh);
  else
    /** BLD #xx:3, Rd */
    bld(system, *rd_b(system, system->dbus.bl), system->dbus.bh);
}

H8_OP(op78)
{
  h8_instruction_t curr = system->dbus;
  h8_long_t address;
  unsigned r1, r2;

  h8_fetch(system);
  address = h8_read_l(system, system->cpu.pc);
  system->cpu.pc += 4;
  r1 = curr.bh;
  r2 = system->dbus.bl;

  switch (system->dbus.a.u)
  {
  case 0x6A:
    if (system->dbus.bh == 0x2)
      /** MOV.B @(d:24, ERs), Rd */
      ms_rd_b(system, erd24(system, r1, address.i), rd_b(system, r2), mov_b);
    else if (system->dbus.bh == 0xA)
      /** MOV.B Rs, @(d:24, ERd) */
      rs_md_b(system, *rd_b(system, r2), erd24(system, r1, address.i), mov_b);
    else
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    break;
  case 0x6B:
    if (system->dbus.bh == 0x2)
      /** MOV.W @(d:24, ERs), Rd */
      ms_rd_w(system, erd24(system, r1, address.i), rd_w(system, r2), mov_w);
    else if (system->dbus.bh == 0xA)
      /** MOV.W Rs, @(d:24, ERd) */
      rs_md_w(system, *rd_w(system, r2), erd24(system, r1, address.i), mov_w);
    else
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op79)
{
  h8_instruction_t curr = system->dbus;

  h8_fetch(system);
  switch (curr.bh)
  {
  case 0:
    /** MOV.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), mov_w);
    break;
  case 1:
    /** ADD.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), add_w);
    break;
  case 2:
    /** CMP.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), cmp_w);
    break;
  case 3:
    /** SUB.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), sub_w);
    break;
  case 4:
    /** OR.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), or_w);
    break;
  case 5:
    /** XOR.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), xor_w);
    break;
  case 6:
    /** AND.W #xx:16, Rd */
    rs_rd_w(system, system->dbus.bits, rd_w(system, curr.bl), and_w);
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op7a)
{
  h8_long_t imm = h8_read_l(system, system->cpu.pc);

  system->cpu.pc += sizeof(h8_long_t);
  switch (system->dbus.bh)
  {
  case 0:
    /** MOV.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), mov_l);
    break;
  case 1:
    /** ADD.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), add_l);
    break;
  case 2:
    /** CMP.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), cmp_l);
    break;
  case 3:
    /** SUB.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), sub_l);
    break;
  case 4:
    /** OR.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), or_l);
    break;
  case 5:
    /** XOR.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), xor_l);
    break;
  case 6:
    /** AND.L #xx:32, ERd */
    rs_rd_l(system, imm, rd_l(system, system->dbus.bl), and_l);
    break;
  default:
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
  }
}

H8_OP(op7b)
{
  /*
   * EEPMOV.W @ER5+, @ER6+
   *
   * The H8/300H encodes the extended block move as 7B D4 59 8F.  R4 is
   * a 16-bit byte count; each transfer advances the pointers by one.  The instruction does not alter CCR.
   */
  if (system->dbus.b.u != 0xD4U)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    return;
  }

  h8_fetch(system);
  if (system->dbus.bits.u != 0x598FU)
  {
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    return;
  }

  unsigned source = system->cpu.regs[5].er.u;
  unsigned destination = system->cpu.regs[6].er.u;
  h8_u16 count = system->cpu.regs[4].word.r.u;
  while (count != 0U)
  {
    const h8_byte_t value = h8_read_b(system, source);
    h8_write_b(system, destination, value);
    source++;
    destination++;
    --count;
  }
  system->cpu.regs[4].word.r.u = 0;
  system->cpu.regs[5].er.u = source;
  system->cpu.regs[6].er.u = destination;
}

H8_OP(op7c)
{
  h8_word_t func = system->dbus.bits;
  h8_byte_t value;

  h8_fetch(system);
  value = h8_read_b(system, er(system, func.l.h));
  if (system->dbus.ah == 0x6 && system->dbus.al == 0x3)
    /** BTST Rs, @ERd */
    btst(system, &value, rd_b(system, system->dbus.bh)->u);
  else if (system->dbus.ah == 0x7)
  {
    unsigned bit = system->dbus.bh;
    switch (system->dbus.al)
    {
    case 0x3:
      /** BTST #xx:3, @ERd */
      btst(system, &value, bit);
      break;
    case 0x4:
      /** BOR/BIOR #xx:3, @ERd */
      if (system->dbus.bh & B1000)
        system->cpu.ccr.flags.c |= !(value.u & (1 << (bit & B0111)));
      else
        system->cpu.ccr.flags.c |= !!(value.u & (1 << (bit & B0111)));
      break;
    case 0x5:
      /** BXOR/BIXOR #xx:3, @ERd */
      if (system->dbus.bh & B1000)
        system->cpu.ccr.flags.c ^= !(value.u & (1 << (bit & B0111)));
      else
        system->cpu.ccr.flags.c ^= !!(value.u & (1 << (bit & B0111)));
      break;
    case 0x6:
      /** BAND/BIAND #xx:3, @ERd */
      if (system->dbus.bh & B1000)
        system->cpu.ccr.flags.c &= !(value.u & (1 << (bit & B0111)));
      else
        system->cpu.ccr.flags.c &= !!(value.u & (1 << (bit & B0111)));
      break;
    case 0x7:
      if (system->dbus.bh & B1000)
        /** BILD #xx:3, @ERd */
        bild(system, value, bit);
      else
        /** BLD #xx:3, @ERd */
        bld(system, value, bit);
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op7d)
{
  h8_word_t func = system->dbus.bits;

  h8_fetch(system);
  if (system->dbus.ah == 0x6)
  {
    switch (system->dbus.al)
    {
    case 0x0:
      /** BSET Rs, @ERd */
      rs_md_b(system, *rd_b(system, system->dbus.bh), er(system, func.l.u), bset);
      break;
    case 0x1:
      /** BNOT Rs, @ERd */
      rs_md_b(system, *rd_b(system, system->dbus.bh), er(system, func.l.u), bnot);
      break;
    case 0x2:
      /** BCLR Rs, @ERd */
      rs_md_b(system, *rd_b(system, system->dbus.bh), er(system, func.l.u), bclr);
      break;
    case 0x7:
    {
      h8_byte_t immediate;

      immediate.u = system->dbus.bh;
      if (system->dbus.bh & B1000)
        /** BIST #xx:3, @ERd */
        rs_md_b(system, immediate, er(system, func.l.u), bist);
      else
        /** BST #xx:3, @ERd */
        rs_md_b(system, immediate, er(system, func.l.u), bst);
      break;
    }
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else if (system->dbus.ah == 0x7)
  {
    h8_byte_t immediate;

    immediate.u = system->dbus.bh;
    switch (system->dbus.al)
    {
    case 0x0:
      /** BSET #xx:3, @ERd */
      rs_md_b(system, immediate, er(system, func.l.h), bset);
      break;
    case 0x1:
      /** BNOT #xx:3, @ERd */
      rs_md_b(system, immediate, er(system, func.l.h), bnot);
      break;
    case 0x2:
      /** BCLR #xx:3, @ERd */
      rs_md_b(system, immediate, er(system, func.l.h), bclr);
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op7e)
{
  h8_word_t func = system->dbus.bits;

  h8_fetch(system);
  if (system->dbus.ah == 0x6 && system->dbus.al == 0x3)
    /** BTST? */
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
  else if (system->dbus.ah == 0x7)
  {
    switch (system->dbus.al)
    {
    case 0x3:
    case 0x4:
    case 0x5:
    case 0x6:
      H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
      break;
    case 0x7:
      if (system->dbus.bh & B1000)
        /** BILD #xx:3, @aa:8 */
        bild(system, h8_read_b(system, aa8(func.l)), system->dbus.bh);
      else
        /** BLD #xx:3, @aa:8 */
        bld(system, h8_read_b(system, aa8(func.l)), system->dbus.bh);
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

H8_OP(op7f)
{
  h8_word_t func = system->dbus.bits;

  h8_fetch(system);
  if (system->dbus.ah == 0x6)
  {
    switch (system->dbus.al)
    {
    case 0x0:
      /** BSET Rs, @aa:8 */
      rs_md_b(system, *rd_b(system, system->dbus.bh), aa8(func.l), bset);
      break;
    case 0x1:
      /** BNOT Rs, @aa:8 */
      rs_md_b(system, *rd_b(system, system->dbus.bh), aa8(func.l), bnot);
      break;
    case 0x2:
      /** BCLR Rs, @aa:8 */
      rs_md_b(system, *rd_b(system, system->dbus.bh), aa8(func.l), bclr);
      break;
    case 0x7:
    {
      h8_byte_t immediate;

      immediate.u = system->dbus.bh;
      if (system->dbus.bh & B1000)
        /** BIST #xx:3, @aa:8 */
        rs_md_b(system, immediate, aa8(func.l), bist);
      else
        /** BST #xx:3, @aa:8 */
        rs_md_b(system, immediate, aa8(func.l), bst);
      break;
    }
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else if (system->dbus.ah == 0x7)
  {
    h8_byte_t immediate;

    immediate.u = system->dbus.bh;
    switch (system->dbus.al)
    {
    case 0x0:
      /** BSET #xx:3, @aa:8 */
      rs_md_b(system, immediate, aa8(func.l), bset);
      break;
    case 0x1:
      /** BNOT #xx:3, @aa:8 */
      rs_md_b(system, immediate, aa8(func.l), bnot);
      break;
    case 0x2:
      /** BCLR #xx:3, @aa:8 */
      rs_md_b(system, immediate, aa8(func.l), bclr);
      break;
    default:
      H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
    }
  }
  else
    H8_ERROR(H8_DEBUG_MALFORMED_OPCODE)
}

#define OP8X(al, reg) \
void op8##al(h8_system_t *system) \
{ \
  /** ADD.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, add_b); \
}
H8_UNROLL(OP8X)

#define OP9X(al, reg) \
void op9##al(h8_system_t *system) \
{ \
  /** ADDX.B #xx:8, Rd */ \
  addx(system, &reg, system->dbus.b); \
}
H8_UNROLL(OP9X)

#define OPAX(al, reg) \
void opa##al(h8_system_t *system) \
{ \
  /** CMP.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, cmp_b); \
}
H8_UNROLL(OPAX)

#define OPBX(al, reg) \
void opb##al(h8_system_t *system) \
{ \
  /** SUBX.B #xx:8, Rd */ \
  subx(system, &reg, system->dbus.b); \
}
H8_UNROLL(OPBX)

#define OPCX(al, reg) \
void opc##al(h8_system_t *system) \
{ \
  /** OR.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, or_b); \
}
H8_UNROLL(OPCX)

#define OPDX(al, reg) \
void opd##al(h8_system_t *system) \
{ \
  /** XOR.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, xor_b); \
}
H8_UNROLL(OPDX)

#define OPEX(al, reg) \
void ope##al(h8_system_t *system) \
{ \
  /** AND.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, and_b); \
}
H8_UNROLL(OPEX)

#define OPFX(al, reg) \
void opf##al(h8_system_t *system) \
{ \
  /** MOV.B #xx:8, Rd */ \
  rs_rd_b(system, system->dbus.b, &reg, mov_b); \
}
H8_UNROLL(OPFX)

static H8_OP_T funcs[256] =
{
  op00, op01, op02, op03, op04, op05, op06, op07,
  op08, op09, op0a, op0b, op0c, op0d, op0e, op0f,
  op10, op11, op12, op13, op14, op15, op16, op17,
  op18, op19, op1a, op1b, op1c, op1d, op1e, op1f,
  op20, op21, op22, op23, op24, op25, op26, op27,
  op28, op29, op2a, op2b, op2c, op2d, op2e, op2f,
  op30, op31, op32, op33, op34, op35, op36, op37,
  op38, op39, op3a, op3b, op3c, op3d, op3e, op3f,
  op40, op41, op42, op43, op44, op45, op46, op47,
  op48, op49, op4a, op4b, op4c, op4d, op4e, op4f,
  op50, op51, op52, op53, op54, op55, op56, NULL,
  op58, op59, op5a, op5b, op5c, op5d, op5e, NULL,
  op60, op61, op62, op63, op64, op65, op66, op67,
  op68, op69, op6a, op6b, op6c, op6d, op6e, op6f,
  op70, op71, op72, op73, NULL, NULL, NULL, op77,
  op78, op79, op7a, op7b, op7c, op7d, op7e, op7f,
  op80, op81, op82, op83, op84, op85, op86, op87,
  op88, op89, op8a, op8b, op8c, op8d, op8e, op8f,
  op90, op91, op92, op93, op94, op95, op96, op97,
  op98, op99, op9a, op9b, op9c, op9d, op9e, op9f,
  opa0, opa1, opa2, opa3, opa4, opa5, opa6, opa7,
  opa8, opa9, opaa, opab, opac, opad, opae, opaf,
  opb0, opb1, opb2, opb3, opb4, opb5, opb6, opb7,
  opb8, opb9, opba, opbb, opbc, opbd, opbe, opbf,
  opc0, opc1, opc2, opc3, opc4, opc5, opc6, opc7,
  opc8, opc9, opca, opcb, opcc, opcd, opce, opcf,
  opd0, opd1, opd2, opd3, opd4, opd5, opd6, opd7,
  opd8, opd9, opda, opdb, opdc, opdd, opde, opdf,
  ope0, ope1, ope2, ope3, ope4, ope5, ope6, ope7,
  ope8, ope9, opea, opeb, opec, oped, opee, opef,
  opf0, opf1, opf2, opf3, opf4, opf5, opf6, opf7,
  opf8, opf9, opfa, opfb, opfc, opfd, opfe, opff
};

void h8_step(h8_system_t *system)
{
  H8_OP_T function;

  if (system->error_code)
    return;

  /** @todo While unusual, executing out of RAM is not illegal */
  if (system->cpu.pc > 0x7FFFF || system->cpu.pc & 1 || system->cpu.pc < 0x0050)
  {
    H8_ERROR(H8_DEBUG_BAD_PC)
    return;
  }

  system->instruction_pc = system->cpu.pc;
  h8_fetch(system);

  function = funcs[system->dbus.a.u];

  if (function)
  {
    unsigned op = system->dbus.a.u;
    unsigned mode = system->dbus.b.u;
    function(system);
    if ((op >= 0x40 && op <= 0x4f) || op == 0x58)
      system->cycles += 2;
    else if (op == 0x54 || op == 0x56)
      system->cycles += 4;
    else if (op == 0x55 || (op >= 0x59 && op <= 0x5f))
      system->cycles += 2;
    else if (op == 0x50 || op == 0x51 || op == 0x53)
      system->cycles += 12;
    else if (op == 0x52)
      system->cycles += 20;
    else if (op == 0x01 && (mode == 0xc0 || mode == 0xd0))
      system->cycles += system->dbus.a.u == (mode == 0xc0 ? 0x52 : 0x53) ? 20 : 12;
  }
  else
  {
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "Undefined opcode - %02X%02X at %04X",
           system->dbus.a.u, system->dbus.b.u, system->cpu.pc - 2);
    H8_ERROR(H8_DEBUG_UNIMPLEMENTED_OPCODE)
  }

  if (system->error_code)
    h8_log(H8_LOG_ERROR, H8_LOG_CPU, "CRITICAL EMULATION ERROR %u at %u",
           system->error_code, system->error_line);

}

void h8_interrupt(h8_system_t *system, unsigned vector)
{
  h8_long_t frame;
  h8_long_t target;

  system->cycles += 4;
  system->instruction_pc = system->cpu.pc;
  frame.u = ((h8_u32)system->cpu.ccr.raw.u << 24) | (system->cpu.pc & 0xFFFFFF);
  system->cpu.regs[7].er.u -= 4;
  h8_write_l(system, system->cpu.regs[7].er.u, frame);
  system->cpu.ccr.raw.u |= 0x80;
  target = h8_read_l(system, vector * 4);
  system->cpu.pc = target.u & 0xFFFFFF;
}
