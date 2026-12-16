import subprocess,re,json,sys
heads=[]
for l in open('build.js'):
    for m in re.finditer(r"\bh([12])\('([^']+)'\)|HEADING_2, pageBreakBefore: true, children: \[new TextRun\('([^']+)'\)",l):
        heads.append((m.group(2),int(m.group(1))-1) if m.group(2) else (m.group(3),1))
n=int(re.search(r'Pages:\s+(\d+)',subprocess.run(['pdfinfo',sys.argv[1]],capture_output=True,text=True).stdout).group(1))
pages=[subprocess.run(['pdftotext','-f',str(i),'-l',str(i),'-layout',sys.argv[1],'-'],capture_output=True,text=True).stdout for i in range(1,n+1)]
out=[];start=2
for t,l in heads:
    for i in range(start,n):
        if any(line.strip()==t for line in pages[i].splitlines()):
            out.append([t,i+1,l]); start=i; break
    else: print('missing',t)
json.dump(out,open('toc.json','w'),indent=0); print(len(out),len(heads))
