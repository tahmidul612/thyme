"""Small helpers for writing clean SVG path data."""
import math


def f(v):
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" else s


def P(*pts):
    return " ".join(f(c) for p in pts for c in p)


def add(a, b, k=1.0):
    return (a[0] + b[0] * k, a[1] + b[1] * k)


def unit(deg):
    a = math.radians(deg)
    return (math.cos(a), math.sin(a))
