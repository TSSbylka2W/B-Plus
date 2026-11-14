n = 50_000
flags = [0] * (n + 1)

i = 2
while i * i <= n:
    if flags[i] == 0:
        for j in range(i * i, n + 1, i):
            flags[j] = 1
    i += 1

count = 0
for k in range(2, n + 1):
    if flags[k] == 0:
        count += 1
print(count)
