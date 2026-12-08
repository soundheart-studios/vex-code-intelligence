/*
 * MSVC only: sqlite-vec 0.1.9 spells its AVX buffer alignment the GCC way,
 * __attribute__((aligned(N))), which cl.exe does not accept. Every header
 * the source uses is included first (their guards make the later includes
 * no-ops), then the spelling is mapped to __declspec(align(N)) for the
 * vendored source alone, which is compiled unchanged. Other compilers build
 * vendor/sqlite-vec/sqlite-vec.c directly.
 */
#include "sqlite-vec.h"

#include <assert.h>
#include <errno.h>
#include <float.h>
#include <inttypes.h>
#include <limits.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <intrin.h>
#include <immintrin.h>

#include "sqlite3ext.h"
#include "sqlite3.h"

#define __attribute__(x) __declspec x
#define aligned(n) align(n)

#include "sqlite-vec.c"
