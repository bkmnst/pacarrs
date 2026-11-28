/* Keep libh8300h's unions and bitfields on the C side of the interface. */
#include <stdint.h>
#include "system.h"

typedef struct {
    uint32_t er[8];
    uint32_t pc;
    uint8_t ccr;
} registers;

typedef struct {
    uint32_t cycles;
    uint32_t error;
    uint32_t error_line;
} step_result;

step_result ncv2_h8_step(registers *regs, unsigned vector, void *bus,
                        h8_bus_read read, h8_bus_write write)
{
    h8_system_t core = {0};
    core.cpu.pc = regs->pc;
    core.cpu.ccr.raw.u = regs->ccr;
    for (unsigned i = 0; i < 8; i++)
        core.cpu.regs[i].er.u = regs->er[i];
    core.memory_context = bus;
    core.read = read;
    core.write = write;

    if (vector)
        h8_interrupt(&core, vector);
    else
        h8_step(&core);

    regs->pc = core.cpu.pc;
    regs->ccr = core.cpu.ccr.raw.u;
    for (unsigned i = 0; i < 8; i++)
        regs->er[i] = core.cpu.regs[i].er.u;
    return (step_result){core.cycles, core.error_code, core.error_line};
}
