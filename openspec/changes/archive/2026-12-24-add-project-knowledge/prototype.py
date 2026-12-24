import json,re,math,os,sys,unicodedata,collections
D=sys.argv[1];Q=json.load(open("q.json"))
STOP=set("a al ante con como cual cuando de del desde donde el ella en es esa ese eso esta este esto ha hay la las le lo los me mi mis mas muy no o para pero por porque que quien se si sin solo son su sus sobre tan te tu un una uno y ya the of to in is and or for it on".split())
def fold(s): return "".join(c for c in unicodedata.normalize("NFD",s.lower()) if unicodedata.category(c)!="Mn")
def stem(w):
  if not STEM: return w
  if len(w)<=4 or w.isdigit(): return w
  for suf in ("amientos","imientos","amiento","imiento","aciones","iciones","acion","icion","adores","ador","adora","amente","mente","ando","iendo","arse","erse","irse","ados","adas","idos","idas","ado","ada","ido","ida","ar","er","ir","an","en","es","os","as","a","e","o","s"):
    if w.endswith(suf) and len(w)-len(suf)>=4: return w[:-len(suf)]
  return w
def tok(s):
  s=re.sub(r"([a-z])([A-Z])",r"\1 \2",s)
  return [stem(w) for w in re.findall(r"[a-z0-9]+",fold(s)) if len(w)>1 and w not in STOP]
def frags():
  for r,_,fs in os.walk(D):
    for f in fs:
      if not f.endswith(".md"): continue
      p=os.path.join(r,f);rel=os.path.relpath(p,D);path=[];buf=[];code=False;title=None
      def out():
        t="\n".join(buf).strip()
        # troceo por párrafos a ~1500
        parts=[];cur=""
        for para in re.split(r"\n\s*\n",t):
          if cur and len(cur)+len(para)>1500: parts.append(cur);cur=""
          cur+=para+"\n\n"
        if cur.strip(): parts.append(cur)
        return [(rel," > ".join(x[1] for x in path),x) for x in parts]
      for l in open(p):
        if l.startswith("```"): code=not code
        m=None if code else re.match(r"^(#{1,6}) (.*)",l)
        if m:
          yield from out();buf=[];n=len(m[1]);path=[x for x in path if x[0]<n]+[(n,m[2].strip())]
        else: buf.append(l.rstrip("\n"))
      yield from out()
F=list(frags())
def run():
  docs=[collections.Counter(tok(t)+tok(h)*HW+tok(r)*HW) for r,h,t in F]
  L=[sum(d.values()) for d in docs];av=sum(L)/len(L);df=collections.Counter(w for d in docs for w in d);N=len(docs)
  h1=h5=hf=0;bad=[]
  for q,ok in Q:
    sc=[]
    for i,d in enumerate(docs):
      s=sum(math.log(1+(N-df[w]+.5)/(df[w]+.5))*d[w]*2.2/(d[w]+1.2*(1-.75+.75*L[i]/av)) for w in set(tok(q)) if w in d)
      if s: sc.append((s,i))
    sc.sort(reverse=True);seen=[]
    for s,i in sc:
      if F[i][0] not in seen: seen.append(F[i][0])
    h1+=any(x in ok for x in seen[:1]);g=any(x in ok for x in seen[:5]);h5+=g
    hf+=any(F[i][0] in ok for _,i in sc[:5])
    if not g: bad.append((q,seen[:3]))
  return h1,h5,hf,bad
print(len(F),"fragmentos")
for STEM in (0,1):
  for HW in (1,3):
    a=run();print("raíz",STEM,"títulos x",HW,"| 1º:",a[0],"| 5 primeros documentos:",a[1],"| en 5 primeros fragmentos:",a[2],"de",len(Q));[print("   falla",b) for b in a[3]]
