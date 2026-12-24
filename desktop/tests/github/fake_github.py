"""测试用的本地 GitHub:HTTPS 代理 + 内存数据。由 run.sh 启动,不接触真实账号。"""
import os,sys,subprocess,socket,ssl,threading,json,re,datetime,io,zipfile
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
head="a"*40 # 测试写下真实提交后,发出前换成它
def note(name):
    p=os.path.join(sys.argv[2],name);return open(p).read().strip() if os.path.exists(p) else None
pulls={7:{"id":7007,"node_id":"P7","number":7,"title":"同步前先比较远端引用","state":"open","draft":False,"merged":False,"merged_at":None,"mergeable":True,"mergeable_state":"clean","rebaseable":True,"body":"减少不必要的拉取。\n\nCloses #3","html_url":R+"/pull/7","user":user("mika"),"labels":[],"assignees":[],"requested_reviewers":[user("lilia")],"requested_teams":[],"milestone":None,"head":{"ref":"feature/sync","sha":head,"label":"acme:feature/sync","repo":repo("aurora",1),"user":user("acme")},"base":{"ref":"main","sha":"b"*40,"label":"acme:main","repo":repo("aurora",1),"user":user("acme")},"comments":1,"review_comments":1,"commits":2,"additions":3,"deletions":1,"changed_files":3,"created_at":t(30),"updated_at":t(2),"closed_at":None,"merge_commit_sha":None,"maintainer_can_modify":True,"auto_merge":None}}
def bot(n,title,**k):pulls[n]={**pulls[7],"id":7000+n,"node_id":f"P{n}","number":n,"title":title,"user":{**user("dependabot[bot]"),"type":"Bot"},"html_url":f"{R}/pull/{n}","head":{**pulls[7]["head"],"ref":f"dependabot/{n}","sha":f"{n:040d}"},**k}
def bots():
    bot(21,"Bump semver from 7.8.0 to 7.8.6");bot(22,"Bump @types/node from 20.1.0 to 22.0.0");bot(23,"Bump vite from 5.4.0 to 6.0.1");bot(24,"Update dependency react to v19");bot(25,"Bump eslint from 8.57.0 to 9.15.0",mergeable_state="unstable")
def run(i,name,c,h,st="completed"):return {"id":i,"name":"CI","display_title":name,"status":st,"conclusion":c,"head_branch":"main","head_sha":head,"event":"push","html_url":f"{R}/actions/runs/{i}","created_at":t(h),"updated_at":t(h),"run_started_at":t(h),"run_number":i,"run_attempt":1,"workflow_id":11,"actor":user("mika"),"triggering_actor":user("mika"),"path":".github/workflows/ci.yml","pull_requests":[],"repository":repo("aurora",1),"head_commit":{"id":head,"message":name,"timestamp":t(h),"author":{"name":"mika","email":"m@example.invalid"}}}
runs=[run(901,"新增更新日志","failure",3),run(900,"初始提交","success",40),run(902,"同步前先比较远端引用",None,0,"in_progress")]
def steps(f):return [{"name":n,"status":"completed","conclusion":"failure" if f and n=="运行测试" else "success","number":i,"started_at":t(3),"completed_at":t(3)} for i,n in enumerate(["检出代码","安装依赖","运行测试"],1)]
def job(i,n,c):return {"id":i,"run_id":901,"name":n,"status":"completed","conclusion":c,"started_at":t(3),"completed_at":t(3),"html_url":R,"steps":steps(c=="failure"),"runner_name":"x","labels":["ubuntu"],"head_sha":head,"run_attempt":1,"workflow_name":"CI"}
patch="@@ -1,3 +1,5 @@\n fn sync() {\n-    pull();\n+    if remote_changed() {\n+        pull();\n+    }\n }"
def changed(name,patch,a,d):return {"sha":name,"filename":name,"status":"modified","additions":a,"deletions":d,"changes":a+d,"patch":patch,"blob_url":R,"raw_url":R}
files=[changed("src/sync.rs",patch,3,1),changed("src/offline.rs","@@ -0,0 +1,40 @@\n"+"\n".join(f"+// 第 {i} 行" for i in range(1,41)),40,0),changed("tests/offline.rs","@@ -8,3 +8,4 @@ fn offline()\n     let app = app();\n+    app.disconnect();\n     app.sync();\n }",1,0)]
# 同一个文件,只算后来的提交时差异不同。
retry=changed("tests/offline.rs","@@ -9,2 +9,3 @@ fn offline()\n     app.disconnect();\n+    app.retry();\n     app.sync();",1,0)
releases=[{"id":31,"tag_name":"v1.0.0","target_commitish":"main","name":"1.0","body":"## 更新\n\n- 新的同步流程\n- 修复冲突提示","draft":False,"prerelease":False,"html_url":R+"/releases/v1.0.0","created_at":t(200),"published_at":t(199),"author":user("mika"),"assets":[{"id":5,"name":"aurora-setup.exe","size":7340032,"download_count":128,"browser_download_url":R+"/d","content_type":"application/octet-stream","state":"uploaded","created_at":t(199),"updated_at":t(199),"uploader":user("mika")}],"upload_url":"https://uploads.github.com/repos/acme/aurora/releases/31/assets{?name,label}","immutable":False,"tarball_url":None,"zipball_url":None}]
releases.append({**releases[0],"id":32,"tag_name":"v1.1.0","name":"1.1","body":"筹备中","draft":True,"published_at":None,"assets":[],"upload_url":releases[0]["upload_url"].replace("/31/","/32/")})
def release(i):return [x for x in releases if x["id"]==int(i)][0]
log="\n".join(f"2026-12-01T08:00:{i%60:02d}.1234567Z {l}" for i,l in enumerate(["##[group]运行测试","cargo test","   Compiling aurora v1.0.0","running 12 tests"]+[f"test sync::case_{k} ... ok" for k in range(11)]+["test sync::remote_changed ... \x1b[31mFAILED\x1b[0m","##[error]Process completed with exit code 101."]))
def bundle():
    f=io.BytesIO()
    with zipfile.ZipFile(f,"w") as z:z.writestr("report/summary.md","# 测试报告\n\n12 项通过,1 项失败。\n");z.writestr("aurora.bin",b"\x00\x01\x02")
    return f.getvalue()
artifacts=[{"id":71,"node_id":"A71","name":"test-report","size_in_bytes":2048,"expired":False,"created_at":t(3),"updated_at":t(3),"expires_at":t(-900),"url":R,"archive_download_url":R,"workflow_run":{"id":901,"head_sha":head,"head_branch":"main"}}]
workflow="name: CI\non:\n  push:\n  workflow_dispatch:\n    inputs:\n      version: { description: 版本号, required: true }\n      channel: { description: 渠道, type: choice, options: [stable, beta] }\n      dry_run: { description: '只检查,不发布', type: boolean }\njobs:\n  lint:\n    name: 检查格式\n    runs-on: ubuntu-latest\n  test:\n    name: 测试\n    needs: lint\n    runs-on: ubuntu-latest\n  package:\n    name: 打包\n    needs: [lint, test]\n    runs-on: ubuntu-latest\n"
threads={"T1":{"id":"T1","isResolved":False,"isOutdated":False,"path":"src/sync.rs","line":2,"originalLine":2,"diffSide":"RIGHT","comments":[("rin","这里要不要处理离线?")]}}
def thread_comment(i,c):return {"id":f"C{i}","databaseId":i,"body":c[1],"createdAt":t(4),"updatedAt":t(4),"url":R,"diffHunk":patch,"author":{"login":c[0]},"replyTo":None}
def connection(nodes):return {"totalCount":len(nodes),"pageInfo":{"hasNextPage":False,"endCursor":None},"nodes":nodes}
category={"id":"DC1","name":"问答","slug":"q-a","description":"","emoji":":pray:","isAnswerable":True}
def person(n):return {"login":n,"avatarUrl":"https://avatars.githubusercontent.com/u/1","url":"https://github.com/"+n}
def dcomment(i,who,body,parent=None):return {"id":i,"author":person(who),"body":body,"createdAt":t(6),"updatedAt":t(6),"url":R,"isAnswer":False,"parent":parent}
def topic(n,title,body,who,cs):return {"id":f"D{n}","number":n,"title":title,"body":body,"category":category,"author":person(who),"closed":False,"locked":False,"createdAt":t(50),"updatedAt":t(6),"url":f"{R}/discussions/{n}","items":cs}
topics={12:topic(12,"如何在内网使用?","公司网络不能直连 GitHub,有推荐的做法吗?","mika",[dcomment("DC_1","rin","可以配置系统代理。"),dcomment("DC_2","mika","试过了,可行。","DC_1")])}
def dview(c):
    d={k:v for k,v in c.items() if k!="parent"};d["replyTo"]={"id":c["parent"]} if c["parent"] else None
    d["replies"]={"totalCount":sum(o["parent"]==c["id"] for x in topics.values() for o in x["items"])};return d
def tview(x):
    d={k:v for k,v in x.items() if k!="items"};a=[c for c in x["items"] if c["isAnswer"]]
    d.update(comments={"totalCount":sum(c["parent"] is None for c in x["items"])},isAnswered=bool(a),answer={"id":a[0]["id"]} if a else None);return d
def found(i):return [c for x in topics.values() for c in x["items"] if c["id"]==i][0]
def inbox_author(n):return {"__typename":"User","login":n}
def inbox_comments(k):return {"nodes":[{"viewerDidAuthor":c["user"]["login"]=="lilia","authorAssociation":c["author_association"],"author":inbox_author(c["user"]["login"])} for c in comments.get(k,[])]}
def inbox_pull(p):
    return {"repository":{"nameWithOwner":"acme/aurora"},"number":p["number"],"title":p["title"],"isDraft":p["draft"],"createdAt":p["created_at"],"updatedAt":p["updated_at"],"headRefName":p["head"]["ref"],"baseRefName":p["base"]["ref"],"headRefOid":p["head"]["sha"],"viewerDidAuthor":False,"mergeable":"MERGEABLE" if p["mergeable"] else "CONFLICTING","mergeStateStatus":p["mergeable_state"].upper(),"reviewDecision":None,"author":{"__typename":p["user"]["type"],"login":p["user"]["login"].replace("[bot]","")},"viewerLatestReview":None,"comments":inbox_comments(p["number"]),"reviewThreads":{"nodes":[{"isResolved":x["isResolved"]} for x in threads.values() if p["number"]==7]},"commits":{"nodes":[{"commit":{"committedDate":t(5),"statusCheckRollup":{"state":"FAILURE" if p["mergeable_state"]=="unstable" else "SUCCESS","contexts":{"checkRunCountsByState":[{"state":"FAILURE" if p["mergeable_state"]=="unstable" else "SUCCESS","count":2}],"statusContextCountsByState":[]}}}}]}}
def inbox_issue(i):return {"repository":{"nameWithOwner":"acme/aurora"},"number":i["number"],"title":i["title"],"createdAt":i["created_at"],"updatedAt":i["updated_at"],"viewerDidAuthor":False,"author":inbox_author(i["user"]["login"]),"comments":inbox_comments(i["number"])}
def inbox_suite(r):return {"status":r["status"].upper(),"conclusion":r["conclusion"] and r["conclusion"].upper(),"updatedAt":r["updated_at"],"branch":{"name":r["head_branch"]},"workflowRun":{"databaseId":r["id"],"event":r["event"],"createdAt":r["created_at"],"workflow":{"databaseId":11,"name":"CI"}}}
def graphql(q,v):
    opened=lambda xs:[x for x in xs.values() if x["state"]=="open"]
    if "InboxPersonal" in q:return {"reviews":{"nodes":[inbox_pull(p) for p in opened(pulls) if p["number"]==7]},"assigned":{"nodes":[inbox_issue(i) for i in opened(issues)]}}
    if "BranchWorkflows" in q:return {"repository":{"defaultBranchRef":{"name":"main"},"object":{"entries":[{"name":"ci.yml","object":{"text":workflow}}]}}}
    if "WorkspaceIssueSearch" in q:
        word=re.fullmatch(r'"(.+)" \(repo:acme/aurora\)',v["q0"]).group(1)
        hit=lambda x,p:{"__typename":"PullRequest" if p else "Issue","number":x["number"],"title":x["title"],("pullState" if p else "state"):"MERGED" if x.get("merged") else x["state"].upper(),"isDraft":x.get("draft",False),"updatedAt":x["updated_at"],"repository":{"nameWithOwner":"acme/aurora"}}
        return {"s0":{"nodes":[hit(x,p) for xs,p in ((pulls,True),(issues,False)) for x in xs.values() if word in x["title"]]}}
    if "InboxRepositories" in q:
        # 测试写下编号后,访客新开一个 Issue。
        ask=os.path.join(sys.argv[2],"ask")
        if os.path.exists(ask):n=int(open(ask).read());os.remove(ask);issues[n]=issue(n,f"访客的问题 {n}")
        if note("bots") and 21 not in pulls:bots()
        return {f"r{k}":{"nameWithOwner":"acme/aurora","viewerPermission":"ADMIN","viewerCanAdminister":True,"defaultBranchRef":{"name":"main","target":{"history":{"nodes":[{"checkSuites":{"nodes":[inbox_suite(r) for r in runs if r["id"]!=902]}}]}}},"pullRequests":{"totalCount":len(opened(pulls)),"nodes":[inbox_pull(p) for p in opened(pulls)]},"issues":{"nodes":[inbox_issue(i) for i in opened(issues)]}} for k in range(len(v)//2)}
    if "esolveReviewThread" in q:threads[v["threadId"]]["isResolved"]="unresolve" not in q;return {"thread":{"id":v["threadId"]}}
    if "addPullRequestReviewThreadReply" in q:
        x=threads[v["threadId"]];x["comments"].append(("lilia",v["body"]));return {"addPullRequestReviewThreadReply":{"comment":thread_comment(len(x["comments"]),x["comments"][-1])}}
    if "createDiscussion(" in q:topics[13]=topic(13,v["title"],v["body"],"lilia",[]);return {"createDiscussion":{"discussion":tview(topics[13])}}
    if "addDiscussionComment" in q:
        x=[x for x in topics.values() if x["id"]==v["discussionId"]][0];c=dcomment(f"DC_{len(x['items'])+10}","lilia",v["body"],v.get("replyToId"));x["items"].append(c);return {"addDiscussionComment":{"comment":dview(c)}}
    if "updateDiscussionComment" in q:c=found(v["commentId"]);c["body"]=v["body"];return {"updateDiscussionComment":{"comment":dview(c)}}
    if "deleteDiscussionComment" in q:
        for x in topics.values():x["items"]=[c for c in x["items"] if c["id"]!=v["id"]]
        return {"deleteDiscussionComment":{"clientMutationId":None}}
    if "DiscussionCommentAsAnswer" in q:
        mark="unmark" not in q;found(v["id"])["isAnswer"]=mark;return {("mark" if mark else "unmark")+"DiscussionCommentAsAnswer":{"discussion":{"id":"D12"}}}
    if "closeDiscussion" in q or "reopenDiscussion" in q:
        close="closeDiscussion" in q
        for x in topics.values():
            if x["id"]==v["id"]:x["closed"]=close
        return {("close" if close else "reopen")+"Discussion":{"discussion":{"id":v["id"]}}}
    if "RepositoryDiscussionMetadata" in q:return {"repository":{"id":"R1","hasDiscussionsEnabled":True,"allCategories":{"nodes":[category]},"creatableCategories":{"nodes":[category]}}}
    if "RepositoryDiscussionCommentReplies" in q:return {"node":{"__typename":"DiscussionComment","discussion":{"repository":{"nameWithOwner":"acme/aurora"}},**{"replies":connection([dview(c) for x in topics.values() for c in x["items"] if c["parent"]==v["commentId"]])}}}
    if "RepositoryDiscussionComments" in q:return {"repository":{"hasDiscussionsEnabled":True,"discussion":{"comments":connection([dview(c) for c in topics[v["number"]]["items"] if c["parent"] is None])}}}
    if "RepositoryDiscussions(" in q:return {"repository":{"hasDiscussionsEnabled":True,"discussions":connection([tview(x) for x in topics.values() if ("CLOSED" if x["closed"] else "OPEN") in (v.get("states") or ["OPEN","CLOSED"])])}}
    if "RepositoryDiscussion(" in q:return {"repository":{"hasDiscussionsEnabled":True,"discussion":tview(topics[v["number"]])}}
    nodes=[{**x,"comments":connection([thread_comment(i,c) for i,c in enumerate(x["comments"],1)])} for x in threads.values()]
    return {"repository":{"projectsV2":{"nodes":[]},"pullRequest":{"reviewDecision":"REVIEW_REQUIRED","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","reviewThreads":connection(nodes)}}}
subscription={"mode":"participating"}
created=[]
def git(m,u,h,b):
    env={**os.environ,"GIT_PROJECT_ROOT":note("repositories"),"GIT_HTTP_EXPORT_ALL":"1","REQUEST_METHOD":m,"PATH_INFO":"/"+u.path.split("/",2)[2],"QUERY_STRING":u.query,"CONTENT_TYPE":h.get("content-type",""),"CONTENT_LENGTH":str(len(b)),"HTTP_CONTENT_ENCODING":h.get("content-encoding",""),"GIT_PROTOCOL":h.get("git-protocol",""),"GIT_CONFIG_COUNT":"1","GIT_CONFIG_KEY_0":"safe.directory","GIT_CONFIG_VALUE_0":"*"}
    head_,_,o=subprocess.run(["git","http-backend"],input=b,env=env,capture_output=True).stdout.partition(b"\r\n\r\n");code=re.search(rb"Status: (\d+)",head_)
    return (code.group(1).decode() if code else "200"),re.search(rb"Content-Type: ([^\r]+)",head_,re.I).group(1).decode(),o
def handle(host,m,path,q,body):
    if host=="github.com":
        if path=="/login/device/code":return 200,{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}
        if path=="/login/oauth/access_token":return 200,{"access_token":"fake-token","token_type":"bearer","scope":"repo,workflow,notifications,read:org,user"}
        return 404,{}
    if host=="uploads.github.com":
        a={"id":len(release(path.split("/")[-2])["assets"])+50,"name":q["name"][0],"label":None,"size":64,"download_count":0,"browser_download_url":R+"/d","content_type":"application/octet-stream","state":"uploaded","created_at":t(0),"updated_at":t(0),"uploader":user("lilia")};release(path.split("/")[-2])["assets"].append(a);return 201,a
    P=path
    if P=="/user/orgs" or P=="/user/memberships/orgs":return 200,[]
    if P=="/user/subscriptions":return 200,[repo("borealis",2)]
    if P=="/licenses":return 200,[{"key":"mit","name":"MIT License","spdx_id":"MIT","url":"https://api.github.com/licenses/mit"}]
    if P=="/user/repos" and m=="POST":
        d=repo(body["name"],77);d.update(owner=user("lilia"),full_name="lilia/"+body["name"],private=body["private"],clone_url=f"https://github.com/lilia/{body['name']}.git");return 201,d
    if P=="/user":return 200,{**user("lilia"),"bio":"","public_repos":2,"followers":0,"following":0,"created_at":t(9000)}
    if P=="/user/repos":return 200,[repo("aurora",1),repo("borealis",2),repo("cirrus",3)]
    if P=="/notifications":return 200,[]
    if P=="/issues":return 200,[i for i in issues.values() if i["state"]=="open"]
    if P=="/graphql":
        return 200,{"data":graphql(body["query"],body.get("variables") or {})}
    if P=="/search/issues":
        s=q.get("q",[""])[0]
        it=[{**issue(7,pulls[7]["title"]),"html_url":R+"/pull/7","pull_request":{"url":"https://api.github.com/repos/acme/aurora/pulls/7","html_url":R+"/pull/7"}}] if "pr" in s and pulls[7]["state"]=="open" else [i for i in issues.values() if i["state"]=="open"]
        return 200,{"total_count":len(it),"incomplete_results":False,"items":it}
    x=re.match(r"/repos/acme/(\w+)(/.*)?$",P)
    if not x:return 404,{"message":"Not Found"}
    n,r=x.group(1),x.group(2) or ""
    if r=="":return 200,repo(n,1)
    if r=="/subscription":
        if m=="PUT":subscription["mode"]="ignored" if body.get("ignored") else "watching"
        if m=="DELETE":subscription["mode"]="participating";return 204,""
        k=subscription["mode"]
        return (404,{"message":"Not Found"}) if k=="participating" else (200,{"subscribed":k=="watching","ignored":k=="ignored","reason":None,"created_at":t(9),"url":R,"repository_url":R})
    if r=="/labels":return 200,[{"id":1,"name":"bug","color":"d73a4a","description":""},{"id":2,"name":"性能","color":"0e8a16","description":""}]
    if r=="/assignees":return 200,[user("lilia"),user("mika")]
    if r.startswith("/contents"):
        if ".github/workflows" in r:
            import base64;return 200,{"type":"file","encoding":"base64","path":".github/workflows/ci.yml","name":"ci.yml","sha":"w","size":len(workflow),"content":base64.b64encode(workflow.encode()).decode()}
        if r in("/contents","/contents/"):return 200,[{"type":"dir","name":"docs","path":"docs","sha":"d","size":0},{"type":"file","name":"README.md","path":"README.md","sha":"r","size":30}]
        import base64;return 200,{"type":"file","encoding":"base64","path":"README.md","name":"README.md","sha":"r","size":30,"content":base64.b64encode("# 远端说明\n".encode()).decode()}
    if n!="aurora":return 200,({"workflow_runs":[],"total_count":0} if "runs" in r else [])
    st=q.get("state",["open"])[0]
    if r=="/issues":
        if m=="POST":
            k=max(issues)+4;issues[k]=issue(k,body["title"],body=body.get("body") or "",labels=[],updated_at=t(0));return 201,issues[k]
        return 200,[i for i in issues.values() if i["state"]==st]
    y=re.match(r"/issues/comments/(\d+)$",r)
    if y:
        k=int(y.group(1))
        for cs in comments.values():
            for c in list(cs):
                if c["id"]!=k:continue
                if m=="DELETE":cs.remove(c);return 204,""
                c["body"]=body["body"];return 200,c
    y=re.match(r"/issues/(\d+)(/\w+)?$",r)
    if y:
        k=int(y.group(1));s=y.group(2)
        if s=="/comments":
            if m=="POST":
                c={"id":99,"node_id":"c99","body":body["body"],"user":user("lilia"),"created_at":t(0),"updated_at":t(0),"html_url":R,"author_association":"OWNER"};comments.setdefault(k,[]).append(c);return 201,c
            return 200,comments.get(k,[])
        if s=="/timeline":return 200,[{**c,"event":"commented","actor":c["user"]} for c in comments.get(k,[])]
        if s:return 200,[]
        if m=="PATCH":issues[k].update({a:([{"name":n,"color":"0e8a16","description":""} for n in b] if a=="labels" else [user(n) for n in b] if a=="assignees" else b) for a,b in body.items() if b is not None})
        return (200,issues[k]) if k in issues else (200,issue(k,pulls[k]["title"]))
    if r=="/pulls":return 200,[p for p in pulls.values() if p["state"]==st]
    if r.startswith("/compare/"):return 200,{"status":"ahead","commits":[{"sha":"c1"*20,"commit":{"message":"离线时跳过远端比较\n\n说明"}},{"sha":head,"commit":{"message":"补充离线测试"}}],"files":[files[1],retry]}
    if r.startswith("/git/refs/heads/") and m=="DELETE":return 204,""
    y=re.match(r"/pulls/(\d+)(/\w+)?$",r)
    if y:
        p=pulls[int(y.group(1))];s=y.group(2)
        if s=="/merge":
            p.update(state="closed",merged=True,merged_at=t(0))
            if p["number"]==22:pulls[23].update(mergeable=False,mergeable_state="dirty")
            return 200,{"sha":head,"merged":True,"message":"ok"}
        if s=="/comments" and m=="POST":
            threads["T2"]={"id":"T2","isResolved":False,"isOutdated":False,"path":body["path"],"line":body["line"],"originalLine":body["line"],"diffSide":body["side"],"comments":[("lilia",body["body"])]}
            return 201,{"id":9,"node_id":"C9","body":body["body"],"user":user("lilia"),"created_at":t(0),"updated_at":t(0),"html_url":R,"path":body["path"],"line":body["line"],"side":body["side"],"commit_id":head}
        if s=="/files":return 200,files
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
        if s=="/artifacts":return 200,{"total_count":1,"artifacts":artifacts}
        if s=="/rerun-failed-jobs":ru.update(status="queued",conclusion=None);return 201,{}
        if s:return 202,{}
        return 200,ru
    if re.match(r"/actions/jobs/\d+/logs",r):return 200,log
    if re.match(r"/actions/jobs/\d+/rerun",r):runs[0].update(status="queued",conclusion=None);return 201,{}
    if r=="/actions/artifacts/71":return 200,artifacts[0]
    if r=="/actions/artifacts/71/zip":return 200,bundle()
    y=re.match(r"/releases/(\d+)$",r)
    if y:
        if m=="PATCH":release(y.group(1)).update(body)
        return 200,release(y.group(1))
    y=re.match(r"/releases/assets/(\d+)$",r)
    if y:
        if m=="DELETE":releases[0]["assets"]=[a for a in releases[0]["assets"] if a["id"]!=int(y.group(1))]
        return 204,""
    if r=="/actions/workflows/11/dispatches":
        if body!={"ref":"main","inputs":{"version":"1.2.0","channel":"beta","dry_run":"true"},"return_run_details":True}:return 422,{"message":"Unexpected inputs provided"}
        runs.append(run(903,"手动发布",None,0,"queued"));return 200,{"workflow_run_id":903}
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
            if host=="github.com" and ".git/" in up.path:
                code,kind,o=git(m,up,h,b);print(code,m,host,u[:120],flush=True)
                s.sendall(f"HTTP/1.1 {code} X\r\ncontent-type: {kind}\r\ncontent-length: {len(o)}\r\n\r\n".encode()+o);continue
            try:body=json.loads(b) if b else {}
            except Exception:body={}
            try:code,d=handle(host,m,up.path,parse_qs(up.query),body)
            except Exception as e:code,d=500,{"message":repr(e)}
            print(code,m,host,u[:120],flush=True)
            o=d if isinstance(d,bytes) else d.encode() if isinstance(d,str) else json.dumps(d).encode()
            real=note("head")
            if real:o=o.replace(head.encode(),real.encode())
            s.sendall(f"HTTP/1.1 {code} X\r\ncontent-type: application/json; charset=utf-8\r\nx-oauth-scopes: repo, workflow, notifications, read:org, user\r\ncontent-length: {len(o)}\r\n\r\n".encode()+o)
    except Exception as e:print("ERR",repr(e),flush=True)
srv=socket.create_server(("127.0.0.1",int(sys.argv[1])))
while True:
    c,_=srv.accept();threading.Thread(target=serve,args=(c,),daemon=True).start()
