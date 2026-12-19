// Sieve of Eratosthenes, n = 50000
#include <stdio.h>
#include <stdint.h>

int main(void) {
    const int64_t n = 50000;
    static int64_t flags[50001];
    for (int64_t i = 2; i * i <= n; i++) {
        if (flags[i] == 0) {
            for (int64_t j = i * i; j <= n; j += i) flags[j] = 1;
        }
    }
    int64_t count = 0;
    for (int64_t k = 2; k <= n; k++) if (flags[k] == 0) count++;
    printf("%lld\n", (long long)count);
    return 0;
}
