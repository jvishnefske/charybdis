/* Byte arithmetic: narrow operands of ~ and -, wrapping, hex output. */
#include <stdint.h>
#include <stdio.h>

static const uint8_t table[8] = { 0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe };

static uint32_t mix(uint32_t h, uint8_t b) {
  int inv = ~b;
  int neg = -b;
  h = (h ^ (uint32_t)inv) * 16777619u;
  h += (uint32_t)neg;
  return h;
}

static uint32_t checksum(const uint8_t *p, uint32_t n) {
  uint32_t h = 2166136261u;
  uint32_t i;
  for (i = 0; i < n; i++) {
    h = mix(h, p[i]);
  }
  return h;
}

int main(void) {
  uint8_t buf[8];
  uint32_t i;
  uint8_t c = 250;
  for (i = 0; i < 8; i++) {
    buf[i] = (uint8_t)(table[7 - i] + c);
    c += 3;
  }
  printf("c=%u first=%u last=%u\n", c, buf[0], buf[7]);
  printf("sum=%x\n", checksum(buf, 8));
  printf("table=%x\n", checksum(table, 8));
  return checksum(buf, 8) == checksum(table, 8) ? 1 : 0;
}
