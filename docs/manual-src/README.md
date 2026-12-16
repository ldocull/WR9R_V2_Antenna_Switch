# Rebuilding the operator's manual

The manual is generated from `build.js` (Node, `docx` package) and converted to PDF with LibreOffice.
`toc.py` reads the page numbers from the PDF for the table of contents, so run the build twice:

```
npm install docx
node build.js ../images out.docx toc.json      # first run: toc.json may be missing or stale
soffice --headless --convert-to pdf out.docx
python3 toc.py out.pdf                         # writes toc.json
node build.js ../images out.docx toc.json
soffice --headless --convert-to pdf out.docx
```

Then copy `out.docx` and `out.pdf` to `docs/WR9R_V2_Antenna_Switch_Operators_Manual.docx` / `.pdf`.
The PC app screenshots in `../images` were taken with the app running against `PC/SwitchPanel/tools/sim_switch.py`.
