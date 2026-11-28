#ifndef H8_EMU_H
#define H8_EMU_H

#include "config.h"
#include "types.h"

typedef union
{
  H8_BITFIELD_8
  (
    /* Carry Flag */
    h8_u8 c : 1,

    /* Overflow Flag */
    h8_u8 v : 1,

    /* Zero Flag */
    h8_u8 z : 1,

    /* Negative Flag */
    h8_u8 n : 1,

    /**
     * User Bit A
     * Can be written and read by LDC, STC, ANDC, ORC, and XORC.
     */
    h8_u8 u : 1,

    /**
     * Half-Carry Flag
     * On byte-size instructions, set on carry on bit 3.
     * On word-size instructions, set on carry on bit 11.
     * On long-size instructions, set on carry on bit 27.
     */
    h8_u8 h : 1,

    /**
     * User Bit B
     * Can be written and read by LDC, STC, ANDC, ORC, and XORC.
     */
    h8_u8 ui : 1,

    /**
     * Interrupt Mask Bit
     * Enables/disables interrupts. Initialized to 1.
     */
    h8_u8 i : 1
  ) flags;
  h8_byte_t raw;
} h8_ccr_t;

typedef union
{
  struct
  {
#if H8_BIG_ENDIAN
    h8_word_t unusable;
    h8_byte_t rh;
    h8_byte_t rl;
#else
    /**
     * The low byte of the R register, ie: 0x67.
     */
    h8_byte_t rl;

    /**
     * The high byte of the R register, ie: 0x45.
     */
    h8_byte_t rh;

    /**
     * Identical to E. Should not be used.
     */
    h8_word_t unusable;
#endif
  } byte;

  struct
  {
#if H8_BIG_ENDIAN
    h8_word_t e;
    h8_word_t r;
#else
    /**
     * The low 16-bit word of a general register, R, ie: 0x4567.
     * Can also be accessed as a set of two 8-bit registers.
     */
    h8_word_t r;

    /**
     * The high 16-bit word of a general register, E, ie: 0x0123.
     * Also known as an extended register.
     */
    h8_word_t e;
#endif
  } word;

  /**
   * A full 32-bit long register, ie: 0x1234567.
   * The combination of the E and R registers.
   */
  h8_long_t er;

} h8_general_reg_t;

typedef struct
{
  /**
   * This 24-bit counter indicates the address of the next instruction the CPU
   * will execute. The length of all CPU instructions is 2 bytes (one word), so
   * the least significant PC bit is ignored. (When an instruction is fetched,
   * the least significant PC bit is regarded as 0). The PC is initialized when
   * the start address is loaded by the vector address generated during reset
   * exception-handling sequence.
   */
  unsigned pc : 24;

  /**
   * This 8-bit register contains internal CPU status information, including an
   * interrupt mask bit (I) and half-carry (H), negative (N), zero (Z),
   * overflow (V), and carry (C) flags. The I bit is initialized to 1 by reset
   * exception-handling sequence, but other bits are not initialized.
   * Some instructions leave flag bits unchanged. Operations can be performed
   * on the CCR bits by the LDC, STC, ANDC, ORC, and XORC instructions. The
   * N, Z, V, and C flags are used as branching conditions for conditional
   * branch (Bcc) instructions.
   */
  h8_ccr_t ccr;

  h8_general_reg_t regs[8];
} h8_cpu_t;

typedef enum
{
  /** Nothing is wrong! */
  H8_DEBUG_NO_ERROR = 0,

  /** The program executed an instruction the emulator does not yet support */
  H8_DEBUG_UNIMPLEMENTED_OPCODE,

  /** The next opcode is unable to be decoded */
  H8_DEBUG_MALFORMED_OPCODE,

  /** An SSU read was attempted on an invalid device */
  H8_DEBUG_BAD_SSU_ACCESS,

  /** The program counter contains an invalid value */
  H8_DEBUG_BAD_PC,

  /** The emulator somehow reached a condition that cannot happen */
  H8_DEBUG_UNREACHABLE_CODE,

  H8_DEBUG_SIZE
} h8_error;

/* ND-1 embedding interface. Width is one byte or one 16-bit bus beat. */
typedef h8_u16 (*h8_bus_read)(void *, h8_u32, unsigned, h8_u32, unsigned);
typedef void (*h8_bus_write)(void *, h8_u32, unsigned, h8_u16, h8_u32, unsigned);

typedef struct h8_system_t
{
  h8_cpu_t cpu;
  h8_instruction_t dbus;
  h8_error error_code;
  unsigned error_line;
  unsigned cycles;
  unsigned instruction_pc;
  void *memory_context;
  h8_bus_read read;
  h8_bus_write write;
} h8_system_t;

void h8_step(h8_system_t *system);
void h8_interrupt(h8_system_t *system, unsigned vector);

#endif
