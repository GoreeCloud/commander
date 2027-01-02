#include "fixture.h"
#include <QCoreApplication>
#include <QTemporaryDir>
#include <QUrl>
#include <QDebug>
#include <sys/stat.h>
#include <unistd.h>
static int bad=0,all=0;
static void check(bool good,const char *what){++all;if(!good){++bad;qCritical().noquote()<<"FAILED"<<what;}}
static QVariantMap find(const Owner &o,const QString &id){for(const auto &p:o.permissions())if(p.toMap()["id"]==id)return p.toMap();return {};}
static QJsonObject json(const QByteArray &t){return QJsonDocument::fromJson(t).object();}
int main(int argc,char **argv){
 qputenv("TZ","America/Chicago");tzset();
 QCoreApplication app(argc,argv);
 const auto fresh=[](QTemporaryDir &d){return fixture::computer(d.path());};
 {
  QTemporaryDir d;const auto p=fresh(d);Owner o(p);o.setNow(fixture::now());o.refresh();
  check(o.device()=="Home Server"&&o.client()=="Claude"&&o.trouble().isEmpty(),"who and where");
  check(o.permissions().size()==8&&!o.stopped()&&!o.partlyStopped(),"every permission is listed");
  check(find(o,"home-server")["title"]=="Run any program"&&find(o,"home-server")["group"]=="phone","any program waits for the phone");
  check(o.permissions()[0].toMap()["id"]=="home-server","what reaches furthest comes first");
  check(find(o,"home-server")["used"]=="3 approved, 1 turned down","how often it was used");
  check(find(o,"home-server")["phones"].toStringList()==QStringList({"goreecloud-phone-01","goreecloud-phone-02"}),"who decides");
  check(find(o,"approval-trial")["group"]=="phone"&&find(o,"goreecloud")["group"]=="once"&&find(o,"commander-look")["group"]=="self","who decides, by kind");
  check(find(o,"commander-look")["title"]=="Use 22 programs"&&find(o,"commander-test")["title"]=="Use cargo","programs");
  check(find(o,"mobile-commander")["warn"]=="Not ready. Your GitHub key is missing","a missing key is said");
  fixture::write(p.config+"/missing-key","x");o.refresh();
  check(find(o,"mobile-commander")["warn"].toString().isEmpty(),"a key that is there is not reported missing");
  check(find(o,"goreecloud")["who"]=="local"&&find(o,"commander-source")["who"]=="mesh","who may use it");
  check(find(o,"home-server")["untilLong"]=="January 25, 7:33 AM","end date in local time");
  check(o.running().size()==1&&o.running()[0].toMap()["command"]=="sleep 1800"&&o.running()[0].toMap()["ran"]=="Running for 6 minutes."&&o.running()[0].toMap()["stops"]=="7:54 PM","what runs");
  check(o.ended().size()==4&&o.ended()[0].toMap()["result"]=="Worked, 30 minutes"&&o.ended()[0].toMap()["when"]=="Today, 6:46 PM"&&o.ended()[2].toMap()["result"]=="Turned down, did not run","what ended");
  check(o.receiptState()=="intact"&&o.receipts().size()==7,"receipts without the quiet ones, and nothing twice");
  check(o.receipts()[0].toMap()["what"]=="git log --oneline -1"&&o.receipts()[0].toMap()["result"]=="Worked","a command in the sandbox with its result");
  check(o.receipts()[5].toMap()["what"]=="Update the clean copy from GitHub"&&!o.receipts()[5].toMap()["mono"].toBool(),"a known command by its name");
  check(o.receipts().last().toMap()["refused"].toBool()&&o.receipts().last().toMap()["how"]=="Not on your list","a refusal");
  // After its end date a permission is shown as ended.
  o.setNow(QDateTime::fromString("2027-01-26T00:00:00Z",Qt::ISODate));o.refresh();
  check(find(o,"home-server")["group"]=="ended"&&find(o,"goreecloud")["group"]=="once","ended by itself");
 }
 { // Ending one permission takes out exactly that one, and keeps the rest of the text as it was.
  QTemporaryDir d;const auto p=fresh(d);Owner o(p);o.setNow(fixture::now());o.refresh();
  const QString f=p.config+"/change-policy.json";const auto before=fixture::read(f);
  for(const QString id:{"commander-look","commander-test","approval-trial"}){
   fixture::write(f,before);QJsonObject want=json(before);QJsonArray left;for(const auto &g:want["grants"].toArray())if(g.toObject()["id"]!=id)left<<g;want["grants"]=left;
   check(o.endPermission("change-policy.json|"+id)&&json(fixture::read(f))==want&&find(o,id).isEmpty(),"exactly one is taken out");
   check(fixture::read(f+".before-app")==before,"the version before is kept");
  }
  for(const QString id:{"commander-look","commander-test"})o.endPermission("change-policy.json|"+id);
  check(json(fixture::read(f))["grants"].toArray().isEmpty()&&json(fixture::read(f))["approvers"].toArray().size()==2,"the last one leaves an empty list");
  struct stat s{};stat(f.toLocal8Bit().constData(),&s);check((s.st_mode&0777)==0600,"only this account can read it");
  check(!o.endPermission("change-policy.json|nothing")&&!o.notice().isEmpty(),"an unknown one is refused, and says so");
  check(!o.endPermission("../config/run-policy.json|home-server")&&json(fixture::read(p.config+"/run-policy.json"))["grants"].toArray().size()==2,"another path is refused");
 }
 { // The stop.
  QTemporaryDir d;const auto p=fresh(d);Owner o(p);o.setNow(fixture::now());o.refresh();
  const QStringList files{"run-policy.json","change-policy.json","merge-policy.json","mesh-policy.json","policy.json"};
  QHash<QString,QJsonObject> before;for(const auto &f:files)before[f]=json(fixture::read(p.config+'/'+f));
  check(o.stopEverything()&&o.stopped(),"everything stops");
  for(const auto &f:files){auto now=json(fixture::read(p.config+'/'+f));check(now["disabled"].toBool(),"each list is stopped");now.remove("disabled");check(now==before[f],"and nothing else changed");}
  check(o.stopEverything(),"stopping twice is fine");
  bool asked=false;o.authorize=[&](std::function<void(bool)> done){asked=true;done(false);};
  o.turnOnAgain();check(asked&&o.stopped()&&!o.notice().isEmpty(),"without the password it stays off");
  o.authorize=[](std::function<void(bool)> done){done(true);};
  o.turnOnAgain();check(!o.stopped()&&!o.partlyStopped()&&o.permissions().size()==8&&o.notice().isEmpty(),"with it, everything is as before");
  // One list that cannot be written must not hide behind the others.
  const QString f=p.config+"/policy.json";QFile::remove(f);check(symlink("/dev/null",f.toLocal8Bit().constData())==0,"a link");
  check(!o.stopEverything()&&o.notice().contains("policy.json")&&json(fixture::read(p.config+"/run-policy.json"))["disabled"].toBool(),"a partial stop says so and stops the rest");
  check(o.trouble()=="policy.json","a list that can't be trusted is reported");
 }
 { // Files that others could change, or that are not valid, give nothing.
  QTemporaryDir d;const auto p=fresh(d);const QString f=p.config+"/run-policy.json";Owner o(p);o.setNow(fixture::now());
  chmod(f.toLocal8Bit().constData(),0666);o.refresh();
  check(o.trouble()=="run-policy.json"&&find(o,"home-server").isEmpty()&&!o.endPermission("run-policy.json|home-server"),"a list that others can change is not trusted");
  fixture::write(f,"{\"schema\": 1, \"grants\": [");o.refresh();check(o.trouble()=="run-policy.json","a damaged list is reported");
 }
 { // A link could point to a file that somebody else prepares. It is not followed, even when it leads to a good list.
  QTemporaryDir d;const auto p=fresh(d);const QString f=p.config+"/run-policy.json",real=d.path()+"/elsewhere.json";Owner o(p);o.setNow(fixture::now());
  check(QFile::rename(f,real)&&symlink(real.toLocal8Bit().constData(),f.toLocal8Bit().constData())==0,"a link to a good list");o.refresh();
  check(o.trouble()=="run-policy.json"&&find(o,"home-server").isEmpty(),"a link is not trusted");
  const auto before=fixture::read(real);check(!o.stopEverything()&&!o.endPermission("run-policy.json|home-server")&&fixture::read(real)==before,"and nothing is written through it");
 }
 { // A list that names something twice has two meanings. Changing the wrong one must not pass for success.
  QByteArray out;const QByteArray twice="{\"schema\": 1, \"grants\": [{\"id\": \"a\"}, {\"id\": \"b\"}], \"grants\": [{\"id\": \"a\"}, {\"id\": \"c\"}]}";
  check(!Owner::takeOut(twice,"a",&out)&&out.isEmpty(),"two lists of permissions are refused");
  check(!Owner::takeOut("{\"grants\": [{\"id\": \"a\"}, {\"id\": \"a\"}]}","a",&out),"the same permission twice is refused");
  check(!Owner::setDisabled("{\"disabled\": false, \"schema\": 1, \"disabled\": false}",true,&out)&&out.isEmpty(),"two stops are refused");
  check(Owner::setDisabled("{\"disabled\": false, \"schema\": 1}",true,&out)&&out=="{\"disabled\": true, \"schema\": 1}","one is changed in its place");
 }
 { // Stopping one command.
  QTemporaryDir d;const auto p=fresh(d);Owner o(p);o.setNow(fixture::now());o.refresh();
  check(o.stopCommand("r7")&&QFile::exists(p.state+"/runs/r7.stop")&&o.running()[0].toMap()["stopping"].toBool(),"the running one is told to stop");
  check(!o.stopCommand("r6")&&!QFile::exists(p.state+"/runs/r6.stop")&&!o.stopCommand("../r7")&&!o.stopCommand(""),"nothing else is");
 }
 { // The receipts.
  const auto verdict=[&](const std::function<QByteArray(QByteArray)> &spoil){QTemporaryDir d;const auto p=fresh(d);const QString f=p.state+"/receipts-ask.jsonl";fixture::write(f,spoil(fixture::read(f)));Owner o(p);o.setNow(fixture::now());o.refresh();return o.receiptState();};
  check(verdict([](QByteArray t){return t;})=="intact","untouched");
  check(verdict([](QByteArray t){return t.replace("denied","applied");})=="broken","a changed line");
  check(verdict([](QByteArray t){return t.mid(t.indexOf('\n')+1);})=="broken","the first line missing");
  check(verdict([](QByteArray t){const auto a=t.indexOf('\n')+1;return t.remove(a,t.indexOf('\n',a)+1-a);})=="broken","a line in the middle missing");
  check(verdict([](QByteArray t){return t+"{}\n";})=="broken","something added");
  check(verdict([](QByteArray t){return t+"{\"seq\":4,";})=="intact","a line that is being written is not a fault");
  QTemporaryDir d;const auto p=fresh(d);const QString f=p.state+"/receipts-ask.jsonl";Owner o(p);o.setNow(fixture::now());o.refresh();
  const auto t=fixture::read(f);fixture::write(f,t.left(t.lastIndexOf('\n',t.size()-2)+1));o.refresh();
  {QTemporaryDir n;const auto q=fresh(n);Owner x(q);x.setNow(fixture::now());x.refresh();const auto had=x.receipts().size();const QString g=q.state+"/runs/r9.json";fixture::write(g,fixture::record(9,"discarded","[\"/usr/bin/uptime\"]","2027-01-02T01:29:00Z",{},"goreecloud-phone-01",60));x.refresh();check(x.receipts().size()==had+1,"something new is shown at the next look");}
  check(o.receiptState()=="broken"&&!o.receiptTrouble().isEmpty(),"cut short while the app is open");
  fixture::write(f,t);o.refresh();check(o.receiptState()=="broken","and it stays reported");
  const auto had=o.receipts().size();fixture::write(p.state+"/receipts-run-ask.jsonl",fixture::log({{"2027-01-02T01:30:00Z","Claude","request_command","home-server","-","denied"}}));o.refresh();check(o.receipts().size()==had+1,"the other logs are still followed");
  QDir().mkdir(d.path()+"/out");check(o.saveReceipts(QUrl::fromLocalFile(d.path()+"/out"))&&QDir(d.path()+"/out").entryList(QDir::Dirs|QDir::NoDotAndDotDot).size()==1,"a copy is saved");
  check(!o.saveReceipts(QUrl::fromLocalFile(d.path()+"/nowhere")),"a place that is not there is refused");
  QFile::setPermissions(f,QFileDevice::ReadOwner|QFileDevice::WriteOwner|QFileDevice::ReadOther);Owner other(p);other.refresh();check(other.receiptState()=="broken","a log that others can read is not trusted");
 }
 { // Text that tries to look like something else.
  QTemporaryDir d;const auto p=fresh(d);
  fixture::write(p.state+"/runs/r8.json",fixture::record(8,"running","[\"/usr/bin/echo\",\"a\\u202eb\",\"\",\"two words\"]","2027-01-02T01:30:00Z",{},"goreecloud-phone-01",60));
  Owner o(p);o.setNow(fixture::now());o.refresh();
  check(o.running()[0].toMap()["command"]=="echo a\\u202eb \"\" \"two words\"","hidden characters and word limits are visible");
 }
 { QTemporaryDir d;Owner o(fixture::computer(d.path(),true));o.refresh();check(o.permissions().isEmpty()&&!o.stopped()&&o.receiptState()=="none"&&o.trouble().isEmpty(),"a computer without Commander"); }
 qInfo().noquote()<<all-bad<<"of"<<all<<"passed";
 return bad?1:0;
}
