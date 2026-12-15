import io, sys, threading, http.server
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
from playwright.sync_api import sync_playwright
import pymupdf as pdf
if len(sys.argv)>1:
    url=sys.argv[1]
else:
    server=http.server.ThreadingHTTPServer(("127.0.0.1",0),http.server.SimpleHTTPRequestHandler)
    threading.Thread(target=server.serve_forever,daemon=True).start()
    url=f"http://127.0.0.1:{server.server_port}/"
img=Image.new("RGB",(850,450),"white")
ImageDraw.Draw(img).multiline_text((30,20),"DONOR NAME: JUAN CRUZ\nAGE: 45\nHGB: 12.5\nCREA: 1.3\nDOB: 05/23/1980",font=ImageFont.truetype("arial.ttf",40),fill="black",spacing=22)
buf=io.BytesIO()
img.save(buf,format="PNG")
with sync_playwright() as p:
    browser=p.chromium.launch(channel="chrome")
    for width in [360,1280]:
        page=browser.new_page(viewport={"width":width,"height":830})
        page.set_default_timeout(45000)
        page.on("pageerror",lambda e:print("JS",e))
        page.on("console",lambda m:print(m.text[:180]) if m.type=="error" else None)
        page.goto(url)
        page.fill("#pass","wrong")
        assert page.get_attribute("#pass","type")=="password"
        toggle=page.get_by_label("Show password",exact=True)
        toggle.check()
        assert page.get_attribute("#pass","type")=="text" and page.input_value("#pass")=="wrong"
        toggle.uncheck()
        assert page.get_attribute("#pass","type")=="password"
        toggle.check()
        page.press("#pass","Enter")
        page.wait_for_selector("#loginError:not(:empty)")
        assert not toggle.is_checked() and page.get_attribute("#pass","type")=="password"
        page.fill("#pass",(Path.home()/"PMOD-Forms-access.txt").read_text().strip())
        page.press("#pass","Enter")
        page.wait_for_selector("#work")
        requests=[]
        page.on("request",lambda r:requests.append(r.method) if r.url.startswith("http") else None)
        page.set_input_files("#upload",{"name":"example.png","mimeType":"image/png","buffer":buf.getvalue()})
        page.wait_for_selector("#raw:not(:empty)",state="attached")
        print(width,page.inner_text("#scan"),page.inner_text("#count"),page.locator("#raw").text_content())
        assert page.evaluate("document.documentElement.scrollWidth<=innerWidth")
        assert page.inner_text("#count").startswith("5 entries")
        page.fill('#marks [data-id="nationality"]',"Demo")
        page.check('#marks [data-id="female"]')
        page.check('#marks [data-id="male"]')
        assert not page.is_checked('#marks [data-id="female"]')
        page.locator("#pages button").nth(1).click()
        assert page.locator('#marks [data-id="standard_donor"]').count()==1
        assert page.locator('#marks [data-id="wbc_1"]').count()==0
        page.locator("#pages button").nth(2).click()
        page.fill('#marks [data-id="wbc_1"]',"6789")
        assert page.input_value('#marks [data-id="hgb_1"]')=="12.5"
        page.locator("#pages button").first.click()
        page.click("#preview")
        page.select_option("#sections",index=1)
        assert page.input_value('#entries [data-id="nationality"]')=="Demo"
        page.locator("#pages button").nth(2).click()
        page.select_option("#sections",label="Other diagnostic tests")
        assert not page.locator(".culture").evaluate("el=>el.open")
        page.click(".culture summary")
        page.fill('[data-id="blood_culture_1"]',"Test123")
        page.select_option("#sections",label="Cultural studies")
        assert page.input_value('[data-id="blood_culture_1"]')=="Test123"
        page.select_option("#sections",label="Other diagnostic tests")
        assert page.locator(".culture").evaluate("el=>el.open")
        page.locator("#signaturePad").scroll_into_view_if_needed()
        rect=page.locator("#signaturePad").bounding_box()
        page.mouse.move(rect["x"]+15,rect["y"]+10)
        page.mouse.down()
        page.mouse.move(rect["x"]+90,rect["y"]+40,steps=8)
        page.mouse.up()
        page.wait_for_selector("#clearSignature:enabled")
        page.click("#preview")
        page.wait_for_selector("#marks img")
        if width==1280:
            page.click("#clearSignature")
            assert page.locator("#marks img").count()==0
            page.set_input_files("#signatureFile",{"name":"test.png","mimeType":"image/png","buffer":buf.getvalue()})
            page.wait_for_selector("#marks img")
        page.check("#review")
        with page.expect_download() as d:
            page.click("#save")
        doc=pdf.open(stream=d.value.path().read_bytes(),filetype="pdf")
        assert len(doc)==3 and "JUAN CRUZ" in doc[0].get_text()
        assert not doc[0].search_for("CLINICAL PROFILE")
        assert doc[1].search_for("CLINICAL PROFILE")[0].y1 < doc[1].search_for("Donor Classification")[0].y0
        assert not doc[1].search_for("Hematology")
        assert doc[2].search_for("Hematology")[0].y1 < doc[2].search_for("WBC")[0].y0
        for name,value in [("WBC","6789"),("Hgb","12.5")]:
            label=doc[2].search_for(name)[0]
            assert any(148<r.x0<198 and abs(r.y0-label.y0)<3 for r in doc[2].search_for(value))
        assert "Demo" in doc[0].get_text()
        assert doc[2].get_text().count("Test123")==1
        assert "Provider signature" in doc[2].get_text()
        assert any(abs(i["bbox"][1]-755)<1 for i in doc[2].get_image_info())
        page.on("dialog",lambda d:d.accept())
        page.click("#exit")
        assert page.locator("#clearSignature").is_disabled()
        assert not requests, requests
        print("PDF and network OK")
        page.close()
    browser.close()

if len(sys.argv)==1: server.shutdown()

