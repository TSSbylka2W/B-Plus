n = 4000
xs = [0] * n

seed = 12345
for i in range(n):
    seed = (seed * 1103515245 + 12345) % 2147483648
    xs[i] = seed % 100000

for i in range(1, n):
    value = xs[i]
    j = i - 1
    while j >= 0 and xs[j] > value:
        xs[j + 1] = xs[j]
        j -= 1
    xs[j + 1] = value

checksum = 0
for i in range(n):
    checksum = (checksum * 31 + xs[i]) % 1000000007
print(checksum)
