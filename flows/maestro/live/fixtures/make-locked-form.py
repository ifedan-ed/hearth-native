"""Makes locked-form.pdf beside this script, from nothing: a one-page form
locked against changes, as many application forms are (the shape of
hearth-core-pdf's corpus::locked_form, none of a real form's content): a
text field `name`, an empty signature field `signature` (72 to 272 by 40
to 96 points up the page), AES-256 with no password to open it, a
permissions password and /P -1052 (printing, comments, filling and
signing allowed; changing the content, copying and assembling refused).

The live walk uploads it to its account (seed.py) and signs it on each
phone (18-pdf-sign-locked). Run with PyMuPDF installed:
    python3 make-locked-form.py
"""
import os

import fitz

doc = fitz.open()
page = doc.new_page(width=612, height=792)
page.insert_text((72, 120), "Walk application form", fontsize=20)
page.insert_text((72, 190), "Name", fontsize=12)
page.insert_text((72, 680), "Signature", fontsize=12)
name = fitz.Widget()
name.field_type = fitz.PDF_WIDGET_TYPE_TEXT
name.field_name = "name"
name.rect = fitz.Rect(400, 792 - 624, 560, 792 - 600)
page.add_widget(name)
sig = fitz.Widget()
sig.field_type = fitz.PDF_WIDGET_TYPE_SIGNATURE
sig.field_name = "signature"
sig.rect = fitz.Rect(72, 792 - 96, 272, 792 - 40)
page.add_widget(sig)
# An empty field: no "signatures exist" flag (MuPDF sets it with the field).
doc.xref_set_key(doc.pdf_catalog(), "AcroForm/SigFlags", "null")
out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "locked-form.pdf")
doc.save(out, encryption=fitz.PDF_ENCRYPT_AES_256, owner_pw="walk-form-owner", user_pw="", permissions=-1052,
         garbage=3, deflate=True)
print(out, os.path.getsize(out))
