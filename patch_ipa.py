#!/usr/bin/env python3
"""Repunta la IPA de REBORN SENS a tu propio servidor.

Uso:
  # apuntar al servidor de keys (POST /api/licenses/verify-by-key)
  python3 patch_ipa.py --in REBORN_SENS.ipa --out REBORN_SENS_mio.ipa --url https://mi-servidor.com

  # apuntar a un JSON estatico siempre-valido (modo crack total, usa GET)
  python3 patch_ipa.py --in REBORN_SENS.ipa --out REBORN_SENS_crack.ipa --static-url https://mi-servidor.com/verify.json
"""
import argparse, os, shutil, sys, tempfile, zipfile

URL_OFF = 0x2202F0      # literal de la URL (77 bytes max)
LEN_INS = 0x202658      # add x0, x8, #imm  (longitud del literal)
METHOD_INS = 0x202744   # mov w0, "POST" + movk + tag 4 chars

def encode_add_x0_x8(imm):
    return (0x91000000 | (imm << 10) | (8 << 5)) & 0xFFFFFFFF

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--in', dest='inp', required=True)
    ap.add_argument('--out', dest='out', required=True)
    g = ap.add_mutually_exclusive_group(required=True)
    g.add_argument('--url', help='URL base del servidor de keys (se usa POST)')
    g.add_argument('--static-url', help='URL de un verify.json estatico (se usa GET)')
    a = ap.parse_args()

    url = (a.url or a.static_url).encode()
    if a.url:
        url = url + b'/api/licenses/verify-by-key'
    if len(url) > 77:
        sys.exit('URL demasiado larga (%d > 77)' % len(url))

    tmp = tempfile.mkdtemp()
    try:
        with zipfile.ZipFile(a.inp) as z:
            z.extractall(tmp)
        binary = None
        for root, _, files in os.walk(tmp):
            for f in files:
                if f == 'REBORN SENS':
                    binary = os.path.join(root, f)
        if not binary:
            sys.exit('No se encontro el binario "REBORN SENS" dentro de la IPA')
        data = bytearray(open(binary, 'rb').read())

        # 1) URL literal
        data[URL_OFF:URL_OFF+77] = url + b'\x00' * (77 - len(url))
        # 2) longitud del literal
        imm = len(url) - 0x10
        if imm < 0 or imm > 0xFFF:
            sys.exit('longitud de URL fuera de rango')
        data[LEN_INS:LEN_INS+4] = encode_add_x0_x8(imm).to_bytes(4, 'little')
        # 3) metodo (solo en modo estatico: POST -> GET)
        if a.static_url:
            data[METHOD_INS:METHOD_INS+4] = (0x5288A8E0).to_bytes(4, 'little')      # mov w0, #0x4547  ('GE')
            data[METHOD_INS+4:METHOD_INS+8] = (0x72A00A80).to_bytes(4, 'little')    # movk w0, #0x54, lsl #16 ('T')
            data[METHOD_INS+8:METHOD_INS+12] = (0xD2FC6001).to_bytes(4, 'little')   # mov x1, tag 3 chars
        open(binary, 'wb').write(data)

        # re-empaquetar
        if os.path.exists(a.out):
            os.remove(a.out)
        with zipfile.ZipFile(a.out, 'w', zipfile.ZIP_DEFLATED) as z:
            for root, _, files in os.walk(tmp):
                for f in files:
                    p = os.path.join(root, f)
                    z.write(p, os.path.relpath(p, tmp))
        print('OK ->', a.out, '(%d bytes)  URL=%s' % (os.path.getsize(a.out), url.decode()))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

if __name__ == '__main__':
    main()
