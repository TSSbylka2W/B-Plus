// Longest Collatz chain for n < 1_000_000
#include <stdio.h>
#include <stdint.h>

int main(void) {
    int64_t best = 0;
    for (int64_t n = 1; n < 1000000; n++) {
        int64_t x = n;
        int64_t len = 1;
        while (x != 1) {
            if (x % 2 == 0) x = x / 2; else x = 3 * x + 1;
            len += 1;
        }
        if (len > best) best = len;
    }
    printf("%lld\n", (long long)best);
    return 0;
}
