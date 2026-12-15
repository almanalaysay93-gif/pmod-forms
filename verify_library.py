import sys,threading,http.server
from pathlib import Path
from playwright.sync_api import sync_playwright
import pymupdf as pdf
from catalog import FORMS
from PIL import Image, ImageDraw
import io
src=Path(sys.argv[1])
if len(sys.argv)>2:
    url=sys.argv[2]
else:
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),http.server.SimpleHTTPRequestHandler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    url=f"http://127.0.0.1:{server.server_port}/"
img=Image.new("RGB",(220,55),"white")
ImageDraw.Draw(img).line((10,20,100,30,200,5),fill="blue",width=3)
buf=io.BytesIO()
img.save(buf,format="PNG")
with sync_playwright() as p:
    browser=p.chromium.launch(channel="chrome")
    page=browser.new_page()
    page.set_default_timeout(45000)
    errors=[]
    page.on("pageerror",lambda err:errors.append(str(err)))
    page.on("dialog",lambda d:d.accept())
    page.goto(url)
    page.fill("#pass",(Path.home()/"PMOD-Forms-access.txt").read_text().strip())
    page.press("#pass","Enter")
    page.wait_for_selector("#work")
    assert page.locator("#formPicker option").count()==11
    for i,(code,prefix,title) in enumerate(FORMS):
        page.set_viewport_size({"width":360 if i%2==0 else 1280,"height":820})
        page.select_option("#formPicker",code)
        page.wait_for_selector("#formPicker:enabled")
        assert page.inner_text("#formTitle")==title, page.inner_text("#loadState")
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        assert page.locator("#placed [data-index]").count()==0 and page.locator("#clearSignature").is_disabled()
        original=pdf.open(next(src.glob(prefix+"*.pdf")))
        expected=1 if code=="TOD-F10" else len(original)
        assert page.locator("#pageList button").count()==expected
        for j in range(expected):
            page.locator("#pageList button").nth(j).click()
            page.locator("#backgroundPage").evaluate("img => img.decode()")
            page.click('[data-mode=text]')
            page.locator("#original").click(position={"x":40,"y":120})
            assert page.evaluate("document.activeElement.id")=="inlineText"
            page.keyboard.type("Sample")
            page.keyboard.press("Enter")
            page.locator("#placed .editable").first.click()
            page.keyboard.type("Sample123")
            page.keyboard.press("Enter")
            page.click('[data-mode=check]')
            page.locator("#original").click(position={"x":100,"y":140})
            page.click("#undoMark")
            page.locator("#original").click(position={"x":110,"y":140})
        page.set_input_files("#signatureFile",{"name":"test.png","mimeType":"image/png","buffer":buf.getvalue()})
        page.wait_for_selector("#clearSignature:enabled")
        page.click('[data-mode=sign]')
        page.locator("#original").click(position={"x":110,"y":235})
        assert page.locator("#placed img").count()==1
        page.check("#review")
        with page.expect_download() as download:
            page.click("#save")
        out=pdf.open(stream=download.value.path().read_bytes(),filetype="pdf")
        assert len(out)==expected
        if code=="TOD-F10":
            assert len(out[0].search_for("Date:"))==len(original[0].search_for("Date:"))+2
            assert "Page 2 of 1" not in out[0].get_text()
        for j in range(expected):
            op=original[j]
            assert out[j].rect==op.rect
            assert "Sample123" in out[j].get_text()
            assert op.get_text().strip() in out[j].get_text()
        assert len(out[-1].get_image_info())>len(original[expected-1].get_image_info())
        assert not errors,errors
        print(code,len(out),"passed")
    page.select_option("#formPicker","")
    page.wait_for_selector("#ddrfPanel")
    assert not errors
    browser.close()
