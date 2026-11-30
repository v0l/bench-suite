#!/usr/bin/env python3
"""Saves one frame from a QEMU VNC server as a PNG: vnc-shot.py HOST PORT OUT.png"""
import socket
import struct
import sys
import time

from PIL import Image


def read(sock, count):
    data = b""
    while len(data) < count:
        chunk = sock.recv(count - len(data))
        if not chunk:
            raise EOFError("vnc closed")
        data += chunk
    return data


def main():
    host, port, out = sys.argv[1], int(sys.argv[2]), sys.argv[3]
    sock = socket.create_connection((host, port), timeout=20)
    read(sock, 12)
    sock.sendall(b"RFB 003.008\n")
    kinds = read(sock, 1)[0]
    read(sock, kinds)
    sock.sendall(b"\x01")
    assert struct.unpack(">I", read(sock, 4))[0] == 0, "vnc security failed"
    sock.sendall(b"\x01")
    width, height = struct.unpack(">HH", read(sock, 4))
    read(sock, 16)
    read(sock, struct.unpack(">I", read(sock, 4))[0])
    sock.sendall(struct.pack(">BxxxBBBBHHHBBBxxx", 0, 32, 24, 0, 1, 255, 255, 255, 16, 8, 0))
    sock.sendall(struct.pack(">BxH", 2, 1) + struct.pack(">i", 0))
    frame = Image.new("RGB", (width, height))
    deadline = time.time() + 15
    painted = False
    while time.time() < deadline:
        sock.sendall(struct.pack(">BBHHHH", 3, 0 if painted else 1, 0, 0, width, height))
        kind = read(sock, 1)[0]
        if kind != 0:
            raise SystemExit(f"unexpected vnc message {kind}")
        read(sock, 1)
        rects = struct.unpack(">H", read(sock, 2))[0]
        for _ in range(rects):
            x, y, w, h, enc = struct.unpack(">HHHHi", read(sock, 12))
            if enc != 0:
                raise SystemExit(f"unexpected encoding {enc}")
            pixels = read(sock, w * h * 4)
            frame.paste(Image.frombuffer("RGB", (w, h), pixels, "raw", "BGRX", 0, 1), (x, y))
            painted = True
        if painted:
            break
    frame.save(out)


main()
