"""测试用的本地 GitHub:HTTPS 代理 + 内存数据。由 run.sh 启动,不接触真实账号。"""
import sys,socket,ssl,threading,json,re,datetime
from urllib.parse import urlparse,parse_qs
now=datetime.datetime.now(datetime.timezone.utc)
def t(h):return (now-datetime.timedelta(hours=h)).strftime('%Y-%m-%dT%H:%M:%SZ')
def user(n):return {"login":n,"id":abs(hash(n))%9999,"avatar_url":"https://avatars.githubusercontent.com/u/1","html_url":"https://github.com/"+n,"type":"User","name":n}
R="https://github.com/acme/aurora"
def repo(n,i):return {"id":i,"name":n,"full_name":"acme/"+n,"owner":user("acme"),"private":False,"visibility":"public","disabled":False,"archived":False,"description":"示例服务 "+n,"default_branch":"main","created_at":t(900),"updated_at":t(5*i),"pushed_at":t(5*i),"clone_url":f"https://github.com/acme/{n}.git","html_url":"https://github.com/acme/"+n,"fork":False,"is_template":False,"language":"Rust","topics":[],"stargazers_count":12,"forks_count":3,"watchers_count":1,"open_issues_count":2,"license":None,"permissions":{"admin":True,"push":True,"pull":True,"maintain":True,"triage":True}}
def issue(n,title,st="open",**k):
    d={"id":1000+n,"node_id":f"I{n}","number":n,"title":title,"state":st,"body":"启动后**首次同步**会等待约 5 秒。\n\n1. 打开仓库\n2. 点击检查更新\n\n```\ngit fetch --all\n```\n","html_url":f"{R}/issues/{n}","user":user("mika"),"labels":[{"name":"bug","color":"d73a4a","description":""}],"assignees":[user("lilia")],"assignee":user("lilia"),"milestone":None,"comments":1,"created_at":t(72),"updated_at":t(n),"closed_at":None,"locked":False,"repository_url":"https://api.github.com/repos/acme/aurora","repository":repo("aurora",1),"author_association":"MEMBER"};d.update(k);return d
issues={3:issue(3,"首次同步明显偏慢"),5:issue(5,"深色主题下分隔线过淡")}
comments={3:[{"id":1,"node_id":"c1","body":"我这边也能复现,网络正常。","user":user("rin"),"created_at":t(20),"updated_at":t(20),"html_url":R+"/issues/3#c1","author_association":"MEMBER"}]}
head="a"*40
pulls={7:{"id":7007,"node_id":"P7","number":7,"title":"同步前先比较远端引用","state":"open","draft":False,"merged":False,"merged_at":None,"mergeable":True,"mergeable_state":"clean","rebaseable":True,"body":"减少不必要的拉取。\n\nCloses #3","html_url":R+"/pull/7","user":user("mika"),"labels":[],"assignees":[],"requested_reviewers":[user("lilia")],"requested_teams":[],"milestone":None,"head":{"ref":"feature/sync","sha":head,"label":"acme:feature/sync","repo":repo("aurora",1),"user":user("acme")},"base":{"ref":"main","sha":"b"*40,"label":"acme:main","repo":repo("aurora",1),"user":user("acme")},"comments":1,"review_comments":1,"commits":2,"additions":3,"deletions":1,"changed_files":1,"created_at":t(30),"updated_at":t(2),"closed_at":None,"merge_commit_sha":None,"maintainer_can_modify":True,"auto_merge":None}}
def run(i,name,c,h,st="completed"):return {"id":i,"name":"CI","display_title":name,"status":st,"conclusion":c,"head_branch":"main","head_sha":head,"event":"push","html_url":f"{R}/actions/runs/{i}","created_at":t(h),"updated_at":t(h),"run_started_at":t(h),"run_number":i,"run_attempt":1,"workflow_id":11,"actor":user("mika"),"triggering_actor":user("mika"),"path":".github/workflows/ci.yml","pull_requests":[],"repository":repo("aurora",1),"head_commit":{"id":head,"message":name,"timestamp":t(h),"author":{"name":"mika","email":"m@example.invalid"}}}
runs=[run(901,"新增更新日志","failure",3),run(900,"初始提交","success",40),run(902,"同步前先比较远端引用",None,0,"in_progress")]
def steps(f):return [{"name":n,"status":"completed","conclusion":"failure" if f and n=="运行测试" else "success","number":i,"started_at":t(3),"completed_at":t(3)} for i,n in enumerate(["检出代码","安装依赖","运行测试"],1)]
def job(i,n,c):return {"id":i,"run_id":901,"name":n,"status":"completed","conclusion":c,"started_at":t(3),"completed_at":t(3),"html_url":R,"steps":steps(c=="failure"),"runner_name":"x","labels":["ubuntu"],"head_sha":head,"run_attempt":1,"workflow_name":"CI"}
patch="@@ -1,3 +1,5 @@\n fn sync() {\n-    pull();\n+    if remote_changed() {\n+        pull();\n+    }\n }"
releases=[{"id":31,"tag_name":"v1.0.0","target_commitish":"main","name":"1.0","body":"## 更新\n\n- 新的同步流程\n- 修复冲突提示","draft":False,"prerelease":False,"html_url":R+"/releases/v1.0.0","created_at":t(200),"published_at":t(199),"author":user("mika"),"assets":[{"id":5,"name":"aurora-setup.exe","size":7340032,"download_count":128,"browser_download_url":R+"/d","content_type":"application/octet-stream","state":"uploaded","created_at":t(199),"updated_at":t(199),"uploader":user("mika")}],"upload_url":"","tarball_url":None,"zipball_url":None}]
log="\n".join(f"2026-12-01T08:00:{i%60:02d}.1234567Z {l}" for i,l in enumerate(["##[group]运行测试","cargo test","   Compiling aurora v1.0.0","running 12 tests"]+[f"test sync::case_{k} ... ok" for k in range(11)]+["test sync::remote_changed ... \x1b[31mFAILED\x1b[0m","##[error]Process completed with exit code 101."]))
def handle(host,m,path,q,body):
    if host=="github.com":
        if path=="/login/device/code":return 200,{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}
        if path=="/login/oauth/access_token":return 200,{"access_token":"fake-token","token_type":"bearer","scope":"repo,workflow,notifications,read:org,user"}
        return 404,{}
    P=path
    if P=="/user":return 200,{**user("lilia"),"bio":"","public_repos":2,"followers":0,"following":0,"created_at":t(9000)}
    if P=="/user/repos":return 200,[repo("aurora",1),repo("borealis",2),repo("cirrus",3)]
    if P=="/notifications":return 200,[]
    if P=="/issues":return 200,[i for i in issues.values() if i["state"]=="open"]
    if P=="/graphql":
        return 200,{"data":{"repository":{"projectsV2":{"nodes":[]},"pullRequest":{"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","reviewThreads":{"pageInfo":{"hasNextPage":False,"endCursor":None},"nodes":[{"id":"T1","isResolved":False,"isOutdated":False,"path":"src/sync.rs","line":2,"originalLine":2,"diffSide":"RIGHT","comments":{"pageInfo":{"hasNextPage":False,"endCursor":None},"nodes":[{"id":"C1","databaseId":1,"body":"这里要不要处理离线?","createdAt":t(4),"updatedAt":t(4),"url":R,"diffHunk":patch,"author":{"login":"rin"},"replyTo":None}]}}]}}}}}
    if P=="/search/issues":
        s=q.get("q",[""])[0]
        it=[{**issue(7,pulls[7]["title"]),"html_url":R+"/pull/7","pull_request":{"url":"https://api.github.com/repos/acme/aurora/pulls/7","html_url":R+"/pull/7"}}] if "pr" in s and pulls[7]["state"]=="open" else [i for i in issues.values() if i["state"]=="open"]
        return 200,{"total_count":len(it),"incomplete_results":False,"items":it}
    x=re.match(r"/repos/acme/(\w+)(/.*)?$",P)
    if not x:return 404,{"message":"Not Found"}
    n,r=x.group(1),x.group(2) or ""
    if r=="":return 200,repo(n,1)
    if n!="aurora":return 200,({"workflow_runs":[],"total_count":0} if "runs" in r else [])
    st=q.get("state",["open"])[0]
    if r=="/issues":
        if m=="POST":
            k=max(issues)+4;issues[k]=issue(k,body["title"],body=body.get("body") or "",labels=[],updated_at=t(0));return 201,issues[k]
        return 200,[i for i in issues.values() if i["state"]==st]
    y=re.match(r"/issues/(\d+)(/\w+)?$",r)
    if y:
        k=int(y.group(1));s=y.group(2)
        if s=="/comments":
            if m=="POST":
                c={"id":99,"node_id":"c99","body":body["body"],"user":user("lilia"),"created_at":t(0),"updated_at":t(0),"html_url":R,"author_association":"OWNER"};comments.setdefault(k,[]).append(c);return 201,c
            return 200,comments.get(k,[])
        if s=="/timeline":return 200,[{**c,"event":"commented","actor":c["user"]} for c in comments.get(k,[])]
        if s:return 200,[]
        if m=="PATCH":issues[k].update({a:b for a,b in body.items() if b is not None})
        return (200,issues[k]) if k in issues else (200,issue(k,pulls[k]["title"]))
    if r=="/pulls":return 200,[p for p in pulls.values() if p["state"]==st]
    y=re.match(r"/pulls/(\d+)(/\w+)?$",r)
    if y:
        p=pulls[int(y.group(1))];s=y.group(2)
        if s=="/merge":p.update(state="closed",merged=True,merged_at=t(0));return 200,{"sha":head,"merged":True,"message":"ok"}
        if s=="/files":return 200,[{"sha":"x","filename":"src/sync.rs","status":"modified","additions":3,"deletions":1,"changes":4,"patch":patch,"blob_url":R,"raw_url":R}]
        if s=="/reviews":
            if m=="POST":return 200,{"id":1,"user":user("lilia"),"body":"","state":"APPROVED","submitted_at":t(0),"html_url":R,"commit_id":head}
            return 200,[{"id":2,"node_id":"r2","user":user("rin"),"body":"思路没问题。","state":"COMMENTED","submitted_at":t(5),"html_url":R,"commit_id":head}]
        if s:return 200,[]
        return 200,p
    if r.endswith("/check-runs"):return 200,{"total_count":2,"check_runs":[{"id":1,"name":"测试","status":"completed","conclusion":"success","html_url":R,"details_url":R,"started_at":t(2),"completed_at":t(2),"head_sha":head,"app":{"name":"GitHub Actions","slug":"github-actions"},"output":{}},{"id":2,"name":"构建 Windows","status":"in_progress","conclusion":None,"html_url":R,"details_url":R,"started_at":t(0),"completed_at":None,"head_sha":head,"app":{"name":"GitHub Actions","slug":"github-actions"},"output":{}}]}
    if r=="/actions/runs":return 200,{"total_count":3,"workflow_runs":sorted(runs,key=lambda a:a["created_at"],reverse=True)}
    y=re.match(r"/actions/runs/(\d+)(/[\w-]+)?$",r)
    if y:
        s=y.group(2);ru=[a for a in runs if a["id"]==int(y.group(1))][0]
        if s=="/jobs":return 200,{"total_count":2,"jobs":[job(1,"检查格式","success"),job(2,"测试","failure" if ru["conclusion"]=="failure" else "success")]}
        if s=="/artifacts":return 200,{"total_count":0,"artifacts":[]}
        if s=="/rerun-failed-jobs":ru.update(status="queued",conclusion=None);return 201,{}
        if s:return 202,{}
        return 200,ru
    if re.match(r"/actions/jobs/\d+/logs",r):return 200,log
    if r=="/actions/workflows" or r.startswith("/actions/workflows"):return 200,{"total_count":1,"workflows":[{"id":11,"name":"CI","path":".github/workflows/ci.yml","state":"active","html_url":R,"badge_url":R,"created_at":t(900),"updated_at":t(900)}],"id":11,"name":"CI","path":".github/workflows/ci.yml","state":"active","html_url":R}
    if r=="/releases":return 200,releases
    return 404,{"message":"Not Found"}
ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);ctx.load_cert_chain(sys.argv[2]+"/server.pem",sys.argv[2]+"/server.key")
def serve(c):
    try:
        f=c.makefile('rb');line=f.readline().decode()
        host=line.split()[1].split(':')[0]
        while f.readline().strip():pass
        c.sendall(b"HTTP/1.1 200 OK\r\n\r\n")
        s=ctx.wrap_socket(c,server_side=True);f=s.makefile('rb')
        while True:
            l=f.readline().decode()
            if not l:return
            m,u,_=l.split();h={}
            while (a:=f.readline().decode().strip()):
                k,v=a.split(':',1);h[k.lower()]=v.strip()
            b=f.read(int(h.get('content-length',0)));up=urlparse(u)
            try:body=json.loads(b) if b else {}
            except Exception:body={}
            try:code,d=handle(host,m,up.path,parse_qs(up.query),body)
            except Exception as e:code,d=500,{"message":repr(e)}
            print(code,m,host,u[:120],flush=True)
            o=d.encode() if isinstance(d,str) else json.dumps(d).encode()
            s.sendall(f"HTTP/1.1 {code} X\r\ncontent-type: application/json; charset=utf-8\r\nx-oauth-scopes: repo, workflow, notifications, read:org, user\r\ncontent-length: {len(o)}\r\n\r\n".encode()+o)
    except Exception as e:print("ERR",repr(e),flush=True)
srv=socket.create_server(("127.0.0.1",int(sys.argv[1])))
while True:
    c,_=srv.accept();threading.Thread(target=serve,args=(c,),daemon=True).start()
