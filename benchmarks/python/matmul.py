n = 64
a = [0] * (n * n)
b = [0] * (n * n)
c = [0] * (n * n)

for i in range(n * n):
    a[i] = i % 7
    b[i] = i % 5

for i in range(n):
    for k in range(n):
        for j in range(n):
            c[i * n + j] += a[i * n + k] * b[k * n + j]

print(sum(c))
