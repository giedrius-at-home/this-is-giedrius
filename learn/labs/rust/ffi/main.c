/* Exercise 6, the other direction: a C program that calls Rust.
 *
 * The declaration below is this program's whole knowledge of the Rust
 * function: a name, and the types of its arguments and result. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>

uint32_t lab_fnv1a(const uint8_t *bytes, size_t len);

int main(void) {
    const char *text = "foobar";
    uint32_t hash = lab_fnv1a((const uint8_t *)text, strlen(text));
    /* The published FNV-1a hash of "foobar" is bf9cf968. */
    printf("fnv1a(\"%s\") = %08x\n", text, (unsigned)hash);
    return hash == 0xbf9cf968u ? 0 : 1;
}
