#!/usr/bin/env python3
"""Offline comparison: two pinned public repos; QMD lexical, Graphify AST only.
Requires pre-indexed QMD collections and Graphify graphs; no external model calls.
Run in the same Linux environment for comparable subprocess timings.
"""
import argparse, ast, json, os, re, statistics, subprocess, tempfile, time
from pathlib import Path

p=argparse.ArgumentParser()
p.add_argument("--base",type=Path,default=Path("/bench"))
p.add_argument("--docatlas",default="/bench/docatlas")
p.add_argument("--qmd",default="/bench/qmd/node_modules/.bin/qmd")
p.add_argument("--graphify",default="/bench/venv/bin/graphify")
p.add_argument("--repetitions",type=int,default=3)
p.add_argument("--out",type=Path,required=True)
args=p.parse_args()
base=args.base.resolve()
assert 1<=args.repetitions<=10

cases=[
 ("httpx","maximum duration wait acquiring connection pool timeout","docs/advanced/timeouts.md","PoolTimeout"),
 ("httpx","idle keep alive connections expiration seconds default","docs/advanced/resource-limits.md","keepalive_expiry"),
 ("httpx","digest authentication username password","docs/advanced/authentication.md","DigestAuth"),
 ("httpx","ignore environment variables proxy trust","docs/environment_variables.md","trust_env"),
 ("httpx","streaming responses async context block","docs/async.md","AsyncClient.stream"),
 ("typer","optional cli argument default value none","docs/tutorial/arguments/optional.md","None"),
 ("typer","case insensitive enum choices","docs/tutorial/parameter-types/enum.md","case_sensitive"),
 ("typer","test application standard error output CliRunner","docs/tutorial/testing.md","mix_stderr=False"),
 ("typer","progress bar length not available","docs/tutorial/progressbar.md","length"),
 ("typer","resolve symlinks path validations","docs/tutorial/parameter-types/path.md","resolve_path"),
]
source_files={
 "httpx":["httpx/_client.py","httpx/_config.py","httpx/_auth.py"],
 "typer":["typer/main.py","typer/core.py","typer/models.py"],
}
def call(argv,cwd=None):
    start=time.perf_counter()
    result=subprocess.run(argv,cwd=cwd,stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,encoding="utf-8",errors="replace",timeout=90)
    return result, (time.perf_counter()-start)*1000
def read_json(argv,cwd=None):
    result,ms=call(argv,cwd)
    if result.returncode not in (0,1):
        raise RuntimeError(f"{argv[0]} failed: {result.stderr[-1200:]}")
    return json.loads(result.stdout),ms,len(result.stdout),result.returncode
def med(rows,key):
    return round(statistics.median(r[key] for r in rows),3) if rows else None
def summary(rows):
    return {"n":len(rows),"path_hits":sum(r["path_ok"] for r in rows),"evidence_hits":sum(r["evidence_ok"] for r in rows),
        "median_ms":med(rows,"ms"),"median_output_chars":med(rows,"output_chars")}
def docatlas(repo,q,mode,cache):
    cmd=[args.docatlas,"find","--root",str(base/repo),"--scope","docs","--query",q,"--limit","1","--max-chars","1000"]
    if mode!="scan":cmd.append("--indexed")
    if mode=="persistent":cmd.extend(["--cache-dir",str(cache)])
    data,ms,chars,rc=read_json(cmd)
    hits=data["groups"][0]["hits"]
    hit=hits[0] if hits else {}
    return hit.get("path",""),hit.get("text",""),ms,chars,data.get("index",{}),rc
def qmd(repo,q):
    data,ms,chars,rc=read_json([args.qmd,"--index",repo,"search",q,"-n","1","--format","json"],base/repo)
    hit=data[0] if data else {}
    file=hit.get("file","").split("?",1)[0]
    prefix="qmd://"+repo+"/"
    path="docs/"+file[len(prefix):] if file.startswith(prefix) else file
    return path,hit.get("snippet","")[:1000],ms,chars,{},rc
def score(repo,q,expected,marker,mode,cache,rep):
    fn=qmd if mode=="qmd" else lambda r,q:docatlas(r,q,mode,cache)
    path,body,ms,chars,stats,rc=fn(repo,q)
    return {"repo":repo,"query":q,"expected":expected,"marker":marker,"mode":mode,"repetition":rep,
        "path":path,"path_ok":path==expected,"evidence_ok":path==expected and marker.lower() in body.lower(),
        "ms":round(ms,3),"output_chars":chars,"index":stats,"exit_code":rc}

report={"method":"Same Linux container, pinned public repos, QMD BM25 only; Graphify offline AST extraction only. Top-1 path + marker in returned excerpt, not final answer accuracy. CLI times include process startup. Python ast verifies declarations in selected files. No embeddings, LLM calls, or private repositories.",
 "repos":{},"retrieval":[],"cache":[],"syntax":[],"impact":[]}
for repo in source_files:
    rev=call(["git","-C",str(base/repo),"rev-parse","HEAD"])[0].stdout.strip()
    inv,_,_,_=read_json([args.docatlas,"inventory","--root",str(base/repo),"--scope","docs","--limit","10000"])
    graph=base/"results"/(repo+"-graph")/"graphify-out"/"graph.json"
    g=json.loads(graph.read_text())
    report["repos"][repo]={"commit":rev,"inventory_count":inv.get("total"),"graph_nodes":len(g["nodes"]),"graph_edges":len(g["edges"])}
for repo,q,path,marker in cases:
    assert marker.lower() in (base/repo/path).read_text().lower(),(repo,path,marker)
with tempfile.TemporaryDirectory(prefix="docatlas-persist-benchmark-",dir=base) as c:
    cache=Path(c)
    # Warm persistent cache once for each workspace, but record cold cost separately.
    for repo in source_files:
        first=next(c for c in cases if c[0]==repo)
        row=score(*first,"persistent",cache,-1)
        assert row["index"].get("persistent"),row
        report["cache"].append({"repo":repo,"phase":"cold","ms":row["ms"],"index":row["index"]})
    modes=["scan","indexed","persistent","qmd"]
    for rep in range(args.repetitions):
        for i,case in enumerate(cases):
            order=modes[(i+rep)%4:]+modes[:(i+rep)%4]
            for mode in order:
                row=score(*case,mode,cache,rep)
                report["retrieval"].append(row)
                if mode=="persistent":
                    assert row["index"].get("persistent"),row
    # Separate cross-process cache measurement on a larger fixed corpus.
    with tempfile.TemporaryDirectory(prefix="docatlas-scale-",dir=base) as raw:
        r=Path(raw)
        for i in range(1200):
            target=r/"docs"/f"area-{i//100:02}"/f"topic-{i:04}.md"
            target.parent.mkdir(parents=True,exist_ok=True)
            target.write_text(f"# Topic {i}\n\n## Contract\n\nUnique marker ZED-{i:04}.\n"+"Shared operations background. Review the deployment policy and configuration.\n"*12)
        q="ZED-0731"
        def scale_call(persistent):
            cmd=[args.docatlas,"find","--root",str(r),"--query",q,"--indexed","--limit","1"]
            if persistent:cmd.extend(["--cache-dir",str(cache)])
            data,ms,chars,rc=read_json(cmd)
            assert data["groups"][0]["hits"][0]["path"]=="docs/area-07/topic-0731.md",data
            return {"ms":round(ms,3),"index":data.get("index"),"output_chars":chars}
        cold=scale_call(True)
        report["cache"].append({"repo":"synthetic-1200","phase":"cold",**cold})
        for rep in range(5):
            for persist in ([False,True] if rep%2==0 else [True,False]):
                row=scale_call(persist)
                report["cache"].append({"repo":"synthetic-1200","phase":"reopen" if persist else "in_memory_rebuild",**row})

for repo,files in source_files.items():
    graph=base/"results"/(repo+"-graph")/"graphify-out"/"graph.json"
    nodes=json.loads(graph.read_text())["nodes"]
    cmd=[args.docatlas,"code-symbols","--root",str(base/repo),"--limit","300"]
    for file in files:cmd.extend(["--file",file])
    result,ms,chars,rc=read_json(cmd)
    by_path={x["path"]:x for x in result["files"]}
    for file in files:
        source=(base/repo/file).read_text()
        targets=[]
        for n in ast.walk(ast.parse(source)):
            if isinstance(n,(ast.FunctionDef,ast.AsyncFunctionDef,ast.ClassDef)):
                first=min([n.lineno]+[d.lineno for d in n.decorator_list])
                targets.append((n.name,first,n.lineno))
        symbols=by_path.get(file,{}).get("symbols",[])
        def graph_match(name,lo,hi):
            for n in nodes:
                if n.get("source_file")!=file:continue
                label=n.get("label","").removesuffix("()").split(".")[-1]
                line=re.match(r"L(\d+)",n.get("source_location",""))
                if label==name and line and lo<=int(line.group(1))<=hi:return True
            return False
        dcorrect=sum(any(s["name"]==name and lo<=s["start_line"]<=hi for s in symbols) for name,lo,hi in targets)
        gcorrect=sum(graph_match(name,lo,hi) for name,lo,hi in targets)
        report["syntax"].append({"repo":repo,"file":file,"python_ast_declarations":len(targets),"docatlas_correct":dcorrect,"graphify_correct":gcorrect,
            "docatlas_symbols":len(symbols),"docatlas_truncated":by_path.get(file,{}).get("truncated",True)})
    # Graphify query is actually exercised, but no equivalence is claimed:
    # it traverses a repo-wide graph, unlike DocAtlas's explicit file parser.
    query="Client" if repo=="httpx" else "Typer"
    gresult,gms=call([args.graphify,"explain",query,"--graph",str(graph)],base/repo)
    report["repos"][repo]["graphify_explain"]={"query":query,"exit_code":gresult.returncode,"elapsed_ms":round(gms,3),"output_chars":len(gresult.stdout)}
    changes=["httpx/_config.py"] if repo=="httpx" else ["typer/main.py"]
    cmd=[args.docatlas,"impact","--root",str(base/repo),"--scope","docs","--limit","30"]
    for changed in changes:cmd.extend(["--changed",changed])
    impact,ims,_,_=read_json(cmd)
    report["impact"].append({"repo":repo,"changed":changes,"total":impact["total"],"incomplete":impact["incomplete"],"elapsed_ms":round(ims,3),
        "findings":[{"path":f["path"],"reasons":sorted({r["relation"] for r in f["reasons"]})} for f in impact["findings"]]})
report["summary"]={mode:summary([r for r in report["retrieval"] if r["mode"]==mode]) for mode in ["scan","indexed","persistent","qmd"]}
report["syntax_summary"]={k:sum(r[k] for r in report["syntax"]) for k in ["python_ast_declarations","docatlas_correct","graphify_correct"]}
report["cache_summary"]={phase:{"median_ms":med([r for r in report["cache"] if r["repo"]=="synthetic-1200" and r["phase"]==phase],"ms")} for phase in ["cold","reopen","in_memory_rebuild"]}
args.out.parent.mkdir(parents=True,exist_ok=True)
args.out.write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n")
print(json.dumps({k:report[k] for k in ["repos","summary","syntax","syntax_summary","cache_summary","impact"]},indent=2,ensure_ascii=False))
