#pragma once
// A made-up computer for the tests and the pictures. Nothing in it is real.
#include "owner.h"
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
namespace fixture {
inline bool write(const QString &path,const QByteArray &text){
 QFile f(path);
 return f.open(QIODevice::WriteOnly)&&f.write(text)==text.size()&&f.setPermissions(QFileDevice::ReadOwner|QFileDevice::WriteOwner);
}
inline QByteArray read(const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray();}
struct Line{QByteArray time,client,tool,grant,target,outcome;};
inline QByteArray log(const QList<Line> &lines){
 QByteArray out,last="start";int seq=0;
 for(const auto &l:lines){
  const QByteArray bare="{\"seq\":"+QByteArray::number(++seq)+",\"time\":\""+l.time+"\",\"client\":\""+l.client+"\",\"tool\":\""+l.tool+"\",\"grant\":\""+l.grant+"\",\"target\":\""+l.target+"\",\"outcome\":\""+l.outcome+"\",\"previous\":\""+last+"\",\"hash\":\"";
  last=QCryptographicHash::hash(bare+"\"}",QCryptographicHash::Sha256).toHex();
  out+=bare+last+"\"}\n";
 }
 return out;
}
inline QByteArray record(int id,const QByteArray &state,const QByteArray &words,const QByteArray &at,const QByteArray &ended,const QByteArray &by,int seconds,const QByteArray &code="0",const QByteArray &grant="home-server"){
 const auto s=[](const QByteArray &v){return v.isEmpty()?QByteArray("null"):'"'+v+'"';};
 return "{\"id\":"+QByteArray::number(id)+",\"state\":\""+state+"\",\"nonce\":\"00\",\"asked\":\""+at+"\",\"client\":\"Claude\",\"grant\":\""+grant+"\",\"device\":\"Home Server\",\"title\":\"Run a program\",\"command\":"+words+
  ",\"folder\":\"/home/example/GoreeCloud\",\"place\":\"GoreeCloud\",\"can\":\"do anything\",\"undo\":\"no\",\"affects\":null,\"seconds\":"+QByteArray::number(seconds)+",\"reason\":\"It only waits and changes nothing.\",\"care\":true,\"below\":null,\"decided\":"+s(by)+",\"decided_at\":"+s(by.isEmpty()?QByteArray():at)+",\"started\":"+s(state=="discarded"?QByteArray():at)+",\"ended\":"+s(ended)+",\"exit_code\":"+(ended.isEmpty()||state!="finished"?QByteArray("null"):code)+",\"note\":null}";
}
inline QDateTime now(){return QDateTime::fromString("2027-01-02T01:30:37Z",Qt::ISODate);}
inline Owner::Places computer(const QString &root,bool empty=false){
 const Owner::Places p{root+"/config",root+"/state"};
 QDir().mkpath(p.config);QDir().mkpath(p.state+"/runs");
 if(empty)return p;
 const QByteArray phones="\"approvers\": [\n    {\"name\": \"goreecloud-phone-02\", \"key\": \"00\"},\n    {\"name\": \"goreecloud-phone-01\", \"key\": \"01\"}\n  ]";
 const QByteArray top="{\n  \"schema\": 1,\n  \"device_label\": \"Home Server\",\n  ";
 write(p.config+"/run-policy.json",top+phones+",\n  \"grants\": [\n    {\"id\": \"home-server\", \"folder\": \"/home/example/GoreeCloud\", \"place\": \"GoreeCloud\", \"expires_at\": \"2027-01-25T13:33:33Z\", \"anything\": true,\n     \"commands\": [{\"program\": \"/usr/bin/systemctl\", \"words\": [\"--user\", \"restart\", \"a\"], \"title\": \"Restart Commander's reading link\", \"can\": \"restart a link\", \"undo\": \"It starts again\"}]},\n    {\"id\": \"workshop\", \"folder\": \"/home/example/GoreeCloud/workshop/commander\", \"place\": \"workshop / commander\", \"expires_at\": \"2027-01-25T13:33:33Z\",\n     \"commands\": [{\"program\": \"/usr/bin/git\", \"words\": [\"pull\", \"--ff-only\"], \"title\": \"Update the clean copy from GitHub\", \"can\": \"use the internet and change this clean copy\", \"undo\": \"Git can go back to the version before\"}]}\n  ]\n}\n");
 QByteArray programs;for(int i=0;i<22;++i)programs+=(i?", ":"")+QByteArray("\"/usr/bin/p")+QByteArray::number(i)+'"';
 write(p.config+"/change-policy.json",top+"\"grants\": [\n    {\n      \"id\": \"approval-trial\",\n      \"root\": \"/home/example/GoreeCloud/approval-trial\",\n      \"capabilities\": [\"list\", \"read\", \"search\", \"write\"],\n      \"expires_at\": \"2027-01-25T13:33:33Z\"\n    },\n    {\n      \"id\": \"commander-look\",\n      \"root\": \"/home/example/GoreeCloud/workshop/commander\",\n      \"capabilities\": [\"list\", \"read\", \"search\", \"run\"],\n      \"programs\": ["+programs+"],\n      \"expires_at\": \"2027-01-25T13:33:33Z\"\n    },\n    {\n      \"id\": \"commander-test\",\n      \"root\": \"/home/example/GoreeCloud/workshop/commander/service\",\n      \"capabilities\": [\"list\", \"read\", \"run\"],\n      \"programs\": [\"/home/example/bin/cargo\"],\n      \"build\": {\"environment\": {\"NOTE\": \"a } and a ] and a \\\" inside\"}},\n      \"expires_at\": \"2027-01-25T13:33:33Z\"\n    }\n  ],\n  "+phones+"\n}\n");
 write(p.config+"/merge-policy.json",top+"\"token_file\": \""+p.config.toUtf8()+"/missing-key\",\n  "+phones+",\n  \"grants\": [{\"id\": \"mobile-commander\", \"repository\": \"GoreeCloud/mobile-commander\", \"expires_at\": \"2027-01-25T13:33:33Z\"}]\n}\n");
 write(p.config+"/mesh-policy.json",top+"\"grants\": [{\"id\": \"commander-source\", \"root\": \"/home/example/source\", \"capabilities\": [\"list\", \"read\", \"search\"], \"expires_at\": \"2027-01-29T13:33:33Z\"}]\n}\n");
 write(p.config+"/policy.json",top+"\"grants\": [{\"id\": \"goreecloud\", \"root\": \"/home/example/GoreeCloud\", \"capabilities\": [\"list\", \"read\", \"search\", \"write\"], \"changes\": \"apply\", \"expires_at\": \"2027-01-29T13:33:33Z\"}]\n}\n");
 const QString runs=p.state+"/runs/";
 const QByteArray one="goreecloud-phone-01",two="goreecloud-phone-02";
 write(runs+"r1.json",record(1,"finished","[\"/usr/bin/git\",\"pull\",\"--ff-only\"]","2026-12-27T22:04:30Z","2026-12-27T22:04:32Z",two,600,"0","workshop").replace("Run a program","Update the clean copy from GitHub"));
 write(runs+"r4.json",record(4,"discarded","[\"/usr/bin/uptime\"]","2026-12-27T23:29:34Z",{},one,600));
 write(runs+"r5.json",record(5,"finished","[\"/usr/bin/sleep\",\"900\"]","2026-12-28T01:01:19Z","2026-12-28T01:16:19Z",two,900));
 write(runs+"r6.json",record(6,"finished","[\"/usr/bin/sleep\",\"1800\"]","2027-01-02T00:46:02Z","2027-01-02T01:16:02Z",two,1800));
 write(runs+"r7.json",record(7,"running","[\"/usr/bin/sleep\",\"1800\"]","2027-01-02T01:24:37Z",{},one,1800));
 write(p.state+"/receipts-ask.jsonl",log({{"2026-12-27T21:54:10Z","Claude","read_file","private","../private.txt","denied"},{"2027-01-02T01:27:01Z","Claude","start_command","commander-look",".: /usr/bin/git log --oneline -1","ok"},{"2027-01-02T01:27:01Z","Claude","command_ended","commander-look","c1","exit_0"}}));
 write(p.state+"/receipts-run-decide.jsonl",log({{"2027-01-02T01:20:00Z","hub","list_proposals","-","-","ok"},{"2027-01-02T01:24:37Z","hub","decide_proposal","-","/home/example/GoreeCloud: sleep 1800 (r7): apply, signed by goreecloud-phone-01","ok"}}));
 return p;
}
}
