"""Start a visible, private Writer. UNO observes and exports, never pastes."""
import os
from pathlib import Path
import subprocess
import time
import uuid
import xml.etree.ElementTree as ET
import zipfile

import uno
from com.sun.star.beans import PropertyValue
from com.sun.star.connection import NoConnectException

out = Path(os.environ["results"])
assert os.environ["HOME"] == str(out / "home")
profile = out / "writer-profile"
(profile / "user").mkdir(parents=True)
(profile / "user/registrymodifications.xcu").write_text("""<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry">
<item oor:path="/org.openoffice.Office.Common/Misc">
<prop oor:name="ShowTipOfTheDay" oor:op="fuse"><value>false</value></prop>
<prop oor:name="FirstRun" oor:op="fuse"><value>false</value></prop>
</item>
</oor:items>
""")
# Each run has its own named pipe and profile, never a network listener.
pipe = "pipe,name=np" + uuid.uuid4().hex + ";urp;StarOffice.ComponentContext"
program = os.environ.get("WRITER_PROGRAM", "libreoffice")
office = subprocess.Popen([
    program, "-env:UserInstallation=" + profile.as_uri(),
    "--nologo", "--norestore", "--nodefault", "--nofirststartwizard",
    "--accept=" + pipe,
])
desktop = doc = None


def until(ready, message, timeout=24):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if ready():
            return
        if office.poll() is not None:
            raise RuntimeError(f"Writer exited with code {office.returncode}")
        if (out / "writer-close").exists():
            raise RuntimeError("Test stopped")
        time.sleep(0.15)
    raise TimeoutError(message)


try:
    local = uno.getComponentContext()
    resolver = local.ServiceManager.createInstanceWithContext(
        "com.sun.star.bridge.UnoUrlResolver", local
    )

    def connect():
        global desktop
        try:
            context = resolver.resolve("uno:" + pipe)
        except NoConnectException:
            return False
        desktop = context.ServiceManager.createInstanceWithContext(
            "com.sun.star.frame.Desktop", context
        )
        return True

    until(connect, "Writer did not start")
    doc = desktop.loadComponentFromURL("private:factory/swriter", "_blank", 0, ())
    assert doc.supportsService("com.sun.star.text.TextDocument")
    assert doc.Text.String == "" and doc.GraphicObjects.Count == 0
    print("Blank Writer document with 0 images", flush=True)
    (out / "writer-ready").touch()
    until(lambda: doc.GraphicObjects.Count, "Ctrl+V did not insert a graphic")
    assert doc.GraphicObjects.Count == 1
    graphic = doc.GraphicObjects.getByIndex(0).Graphic
    size = graphic.SizePixel
    print(f"Embedded graphic {size.Width}x{size.Height}", flush=True)
    assert (size.Width, size.Height) == (648, 144)
    target = out / "paste.odt"
    fmt = PropertyValue()
    fmt.Name, fmt.Value = "FilterName", "writer8"
    doc.storeToURL(target.as_uri(), (fmt,))
    with zipfile.ZipFile(target) as archive:
        tree = ET.fromstring(archive.read("content.xml"))
        images = tree.findall(".//{urn:oasis:names:tc:opendocument:xmlns:drawing:1.0}image")
        hrefs = [e.attrib["{http://www.w3.org/1999/xlink}href"] for e in images]
        assert len(hrefs) == 1 and hrefs[0].startswith("Pictures/"), hrefs
        payload = archive.read(hrefs[0])
        assert payload.startswith(b"\x89PNG\r\n\x1a\n")
        (out / "writer-pasted.png").write_bytes(payload)
        print(f"Writer exported {hrefs[0]} in ODT", flush=True)
    (out / "writer-done").touch()
    until(lambda: (out / "writer-close").exists(), "Missing screenshot acknowledgement")
finally:
    if doc is not None:
        doc.setModified(False)
        doc.close(True)
    if desktop is not None:
        desktop.terminate()
    try:
        office.wait(timeout=6)
    except subprocess.TimeoutExpired:
        office.terminate()
        office.wait(timeout=6)
