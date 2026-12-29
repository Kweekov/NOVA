"""Run locally on the maintainer's Windows account. No key material in the checkout."""
from pathlib import Path
import base64, hashlib, json, os, sys, tomllib
import win32crypt
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PrivateFormat, NoEncryption, PublicFormat
setup=Path(__file__).resolve().parent
app=setup.parent/"nova-rs"
path=Path(os.environ["LOCALAPPDATA"])/"NOVA-Release-Keys"/"ed25519.dpapi"
pub=app/"assets"/"update.pub"
if "--init" in sys.argv and not pub.exists() and not path.exists():
    key=Ed25519PrivateKey.generate()
    path.parent.mkdir(exist_ok=True)
    with path.open("xb") as f:
        f.write(win32crypt.CryptProtectData(key.private_bytes(Encoding.Raw,PrivateFormat.Raw,NoEncryption()),"NOVA",None,None,None,1))
    pub.write_bytes(key.public_key().public_bytes(Encoding.Raw,PublicFormat.Raw))
    print("Release verification key created")
    sys.exit(0)
key=Ed25519PrivateKey.from_private_bytes(win32crypt.CryptUnprotectData(path.read_bytes(),None,None,None,1)[1])
if key.public_key().public_bytes(Encoding.Raw,PublicFormat.Raw)!=pub.read_bytes():raise ValueError("Wrong signing key")
out=Path(sys.argv[1])
installer=out/"NOVA-10-Setup-x64.exe"
version=tomllib.loads((app/"Cargo.toml").read_text())["package"]["version"]
sha=hashlib.sha256(installer.read_bytes()).hexdigest()
msg=f"NOVA-Windows-x64\n{version}\n{sha}\n".encode()
sig=key.sign(msg)
key.public_key().verify(sig,msg)
(out/"update.json").write_text(json.dumps(dict(version=version,sha256=sha,signature=base64.b64encode(sig).decode()),indent=2)+"\n")
print("Signed", version,sha)
