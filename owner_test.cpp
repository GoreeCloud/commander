#include "ai.h"
#include "fixture.h"
#include "folder.h"
#include "notes.h"
#include <QRegularExpression>
#include <QSettings>
#include <QStandardPaths>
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
#include "ai_test.h"
int main(int argc,char **argv){
 qputenv("TZ","America/Chicago");tzset();
 QCoreApplication app(argc,argv);
 app.setApplicationName("Commander test");app.setOrganizationName("GoreeCloud");
 QTemporaryDir kept;QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,kept.path());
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
 { // The names that stay hidden are the same ones that the device core hides.
  QFile f(DEVICE_CORE_NAMES);const QString text=f.open(QIODevice::ReadOnly)?QString::fromUtf8(f.readAll()):QString();
  const auto list=[&](const QString &name){QStringList out;const auto m=QRegularExpression("const "+name+": &\\[&str\\] =\\s*&\\[([^\\]]*)\\]").match(text);auto i=QRegularExpression("\"([^\"]+)\"").globalMatch(m.captured(1));while(i.hasNext())out<<i.next().captured(1);return out;};
  check(list("SENSITIVE_NAMES").size()>10&&list("SENSITIVE_NAMES")==secretNames().names,"the same names");
  check(!list("SENSITIVE_PREFIXES").isEmpty()&&list("SENSITIVE_PREFIXES")==secretNames().starts&&list("SENSITIVE_SUFFIXES")==secretNames().ends,"the same beginnings and ends");
  check(looksSecret("ID_RSA.old")&&looksSecret("server.PEM")&&!looksSecret("key.txt"),"in capitals too");
 }
 { // Which folders can be shared.
  QTemporaryDir d;const auto p=fresh(d);const QString in=d.path()+"/";
  for(const auto &n:{"garden-notes/plants","garden-notes/secrets",".hidden/x","keyrings/x"})QDir().mkpath(in+n);
  for(const auto &n:{"garden-notes/a.txt","garden-notes/plants/b.txt","garden-notes/plants/c.key","garden-notes/secrets/many.txt","garden-notes/.env"})fixture::write(in+n,"x");
  QFile::link(in+"garden-notes",in+"shortcut");QFile::link("/etc",in+"garden-notes/out");
  const QStringList own{p.config,p.state};
  const auto f=lookAtFolder(in+"garden-notes",own);
  check(f.good&&f.files==2&&f.hidden==3&&!f.more,"files are counted, secrets and shortcuts are not followed");
  const auto no=[&](const QString &path){const auto r=lookAtFolder(path,own);return !r.good&&!r.why.isEmpty()&&r.path.isEmpty();};
  check(no(in+"shortcut"),"a shortcut is refused");
  check(no(in+".hidden/x"),"a hidden folder is refused");
  check(no(in+"keyrings/x"),"a folder with the name of a secret is refused");
  check(no(d.path())&&no(p.config)&&no(p.config+"/..")&&no(p.state+"/runs"),"Commander's own lists are refused, and what contains them");
  check(no(QDir::homePath())&&no("/")&&no(QFileInfo(QDir::homePath()).path()),"the whole home folder is refused");
  check(no("/etc")&&no("/usr/bin")&&no("/proc/self")&&no("/var/lib")&&no("")&&no(in+"nothing")&&no(in+"garden-notes/a.txt"),"the system, other accounts and things that are not folders are refused");
  QDir().mkpath(in+QString::fromUtf8("a\u202eb"));check(no(in+QString::fromUtf8("a\u202eb")),"a name with hidden characters is refused");
 }
 { // Giving access.
  QTemporaryDir d;const auto p=fresh(d);QDir().mkpath(d.path()+"/Garden Notes");fixture::write(d.path()+"/Garden Notes/a.txt","x");
  Owner o(p);o.setNow(fixture::now());o.refresh();
  const QUrl place=QUrl::fromLocalFile(d.path()+"/Garden Notes");
  const QStringList files{"run-policy.json","change-policy.json","merge-policy.json","mesh-policy.json","policy.json"};
  QHash<QString,QByteArray> before;for(const auto &f:files)before[f]=fixture::read(p.config+'/'+f);
  const auto untouched=[&]{for(const auto &f:files)if(fixture::read(p.config+'/'+f)!=before[f])return false;return true;};
  const auto back=[&]{for(const auto &f:files)fixture::write(p.config+'/'+f,before[f]);o.refresh();};
  int asked=0;QString judged;bool yes=true,fine=true;QString told;
  o.authorize=[&](std::function<void(bool)> done){++asked;done(yes);};
  o.accepted=[&](const QString &file,const QString &path){judged=file;return fine&&json(fixture::read(path))["grants"].toArray().size()==json(before[file])["grants"].toArray().size()+1;};
  QObject::connect(&o,&Owner::given,[&](const QString &key){told=key;});
  yes=false;o.give("change",place,"phone",7);check(asked==1&&untouched()&&told.isEmpty()&&!o.notice().isEmpty(),"no password, no access");yes=true;
  fine=false;o.give("change",place,"phone",7);check(untouched()&&told.isEmpty()&&!o.notice().isEmpty()&&QDir(p.config).entryList({".trial*"},QDir::Files|QDir::Hidden).isEmpty(),"what Commander's own program refuses is not saved");fine=true;
  const struct{const char *what,*who,*file;QJsonObject want;} kinds[]{
   {"read","phone","mesh-policy.json",json("{\"capabilities\":[\"list\",\"read\",\"search\"]}")},
   {"change","phone","change-policy.json",json("{\"capabilities\":[\"list\",\"read\",\"search\",\"write\"]}")},
   {"change","nobody","change-policy.json",json("{\"capabilities\":[\"list\",\"read\",\"search\",\"write\"],\"changes\":\"apply\"}")},
   {"run","phone","run-policy.json",json("{\"anything\":true}")}};
  for(const auto &k:kinds){
   back();told.clear();o.give(k.what,place,k.who,7);
   QJsonObject want=k.want;want["id"]="garden-notes";want["expires_at"]="2027-01-09T01:30:37Z";want[QString(k.what)=="run"?"folder":"root"]=d.path()+"/Garden Notes";
   if(QString(k.what)=="run")want["place"]=(d.path().mid(1)+"/Garden Notes").split('/').join(" / ");
   auto now=json(fixture::read(p.config+'/'+k.file));auto grants=now["grants"].toArray();const auto got=grants.last().toObject();grants.removeLast();now["grants"]=grants;
   check(got==want&&now==json(before[k.file])&&judged==k.file&&told==QString(k.file)+"|garden-notes"&&o.notice().isEmpty(),"exactly one permission is added, and it says exactly what was chosen");
   bool others=true;for(const auto &f:files)if(f!=k.file&&fixture::read(p.config+'/'+f)!=before[f])others=false;
   check(others&&fixture::read(p.config+'/'+k.file+".before-app")==before[k.file]&&find(o,"garden-notes")["untilLong"]=="January 8, 7:30 PM","the other lists stay, the old one is kept, and the end is right");
  }
  back();o.give("look",place,"phone",1);const auto look=json(fixture::read(p.config+"/change-policy.json"))["grants"].toArray().last().toObject();
  check(look["capabilities"].toArray().contains("run")&&!look["capabilities"].toArray().contains("write")&&!look["programs"].toArray().isEmpty()&&look["programs"].toArray().first().toString().startsWith("/usr/bin/"),"programs in the sandbox, and no writing");
  o.accepted=[](const QString&,const QString&){return true;};
  o.give("look",place,"phone",1);check(json(fixture::read(p.config+"/change-policy.json"))["grants"].toArray().last().toObject()["id"]=="garden-notes-2","a name is used once");
  back();asked=0;
  for(const int days:{0,-1,2,91,365})o.give("read",place,"phone",days);
  o.give("everything",place,"phone",7);o.give("change",place,"somebody",7);o.give("read",QUrl::fromLocalFile(d.path()+"/nothing"),"phone",7);o.give("read",QUrl::fromLocalFile(p.config),"phone",7);o.give("read",QUrl("https://example.org/x"),"phone",7);
  check(asked==0&&untouched(),"other times, kinds, people and places are refused before the password");
  // The folder is exchanged while the password is being typed.
  o.authorize=[&](std::function<void(bool)> done){QFile::rename(d.path()+"/Garden Notes",d.path()+"/old");QFile::link(QDir::homePath(),d.path()+"/Garden Notes");done(true);};
  o.give("change",place,"phone",7);check(untouched()&&!o.notice().isEmpty(),"a folder that was exchanged meanwhile is refused");
  QFile::remove(d.path()+"/Garden Notes");QFile::rename(d.path()+"/old",d.path()+"/Garden Notes");
  o.authorize=[](std::function<void(bool)> done){done(true);};
  auto none=json(before["change-policy.json"]);none["approvers"]=QJsonArray();fixture::write(p.config+"/change-policy.json",QJsonDocument(none).toJson());
  const auto had=fixture::read(p.config+"/change-policy.json");o.give("change",place,"phone",7);check(fixture::read(p.config+"/change-policy.json")==had&&!o.canGive("change")["good"].toBool()==false,"without a phone, nothing waits for one");
  auto norun=json(before["run-policy.json"]);norun["approvers"]=QJsonArray();fixture::write(p.config+"/run-policy.json",QJsonDocument(norun).toJson());check(!o.canGive("run")["good"].toBool(),"commands need a phone");
  back();o.stopEverything();const auto off=fixture::read(p.config+"/mesh-policy.json");o.give("read",place,"phone",7);check(fixture::read(p.config+"/mesh-policy.json")==off&&o.stopped(),"nothing is given while everything is stopped");
  QTemporaryDir e;Owner bare(fixture::computer(e.path(),true));bare.refresh();check(!bare.canGive("read")["good"].toBool()&&!bare.canGive("read")["why"].toString().isEmpty(),"a computer that is not set up says so");
 }
 { // Adding to the text of a list.
  QByteArray out;const QByteArray one="{\"id\": \"n\"}";
  check(Owner::putIn("{\"schema\": 1, \"grants\": []}",one,&out)&&json(out)["grants"].toArray().size()==1,"to an empty list");
  check(Owner::putIn("{\"grants\": [{\"id\": \"a\", \"x\": \"]}\"}  ] , \"schema\": 1}",one,&out)&&json(out)["grants"].toArray().size()==2&&json(out)["schema"].toInt()==1,"behind the last one");
  out.clear();
  check(!Owner::putIn("{\"grants\": [{\"id\": \"n\"}]}",one,&out)&&!Owner::putIn("{\"schema\": 1}",one,&out)&&!Owner::putIn("{\"grants\": [], \"grants\": [{\"id\": \"b\"}]}",one,&out)&&!Owner::putIn("{\"grants\": []}","{}",&out)&&out.isEmpty(),"never twice, never where it is not clear");
 }
 { // A report leaves private things out.
  QTemporaryDir d;Owner o(fresh(d));o.setNow(fixture::now());const QString home=QDir::homePath(),me=home.section('/',-1);
  const QString r=o.withoutPrivate("In "+home+"/x, "+me+" wrote to someone.else@example.org from 10.11.12.13 with abcdefghij0123456789abcdefgh. Version 6.12.0 on January 2.");
  check(!r.contains(home)&&!r.contains("example.org")&&!r.contains("10.11.12.13")&&!r.contains("abcdefghij0123456789")&&r.contains("~/x")&&r.contains("Version 6.12.0 on January 2."),"names, addresses and keys are taken out, and the rest stays");
  check(me.size()<3||!r.contains(me),"the account name too");
  QDir().mkdir(d.path()+"/out");check(o.saveReport(QUrl::fromLocalFile(d.path()+"/out"),"text")&&QDir(d.path()+"/out").entryList(QDir::Files).size()==1&&!o.saveReport(QUrl::fromLocalFile(d.path()+"/out"),"text")&&!o.saveReport(QUrl(),"text"),"it is saved once, and never over something else");
 }
 { // Messages.
  QTemporaryDir d;const auto p=fresh(d);Owner o(p);o.setNow(fixture::now());o.setLink("up");o.refresh();
  Notes n(&o);QStringList said,sent;bool loud=false;n.desktop=[&](const QString &t,const QString &b,bool u){said<<t+" "+b;loud=u;};
  int answer=1;n.sender=[&](const QStringList &w,std::function<void(int)> done){sent<<w.join(' ');done(answer);};
  n.start();check(said.isEmpty(),"what was there before is not told");
  fixture::write(p.state+"/runs/r8.json",fixture::record(8,"running","[\"/usr/bin/sleep\",\"5\"]","2027-01-02T01:30:00Z",{},"goreecloud-phone-01",60));o.refresh();check(said.size()==1&&said[0].startsWith("A command has started"),"a start");
  n.choose("ended",true);fixture::write(p.state+"/runs/r8.json",fixture::record(8,"finished","[\"/usr/bin/sleep\",\"5\"]","2027-01-02T01:30:00Z","2027-01-02T01:30:05Z","goreecloud-phone-01",60));o.refresh();check(said.size()==2,"an end, when it is chosen");
  fixture::write(p.state+"/receipts-run-ask.jsonl",fixture::log({{"2027-01-02T01:30:00Z","Claude","request_command","home-server","private-name","denied"}}));o.refresh();check(said.size()==3&&said[2].startsWith("Something was refused"),"a refusal");
  o.setLink("down");check(said.size()==4&&said[3].startsWith("The link to Mesh"),"a stopped link");o.setLink("up");
  n.choose("link",false);o.setLink("down");check(said.size()==4,"what is switched off is not told");o.setLink("up");
  o.setNow(QDateTime::fromString("2027-01-23T00:00:00Z",Qt::ISODate));o.refresh();const auto soon=said.size();check(soon==5&&said[4].startsWith("A permission ends soon"),"a permission that ends soon");
  o.refresh();Notes later(&o);later.desktop=n.desktop;later.start();check(said.size()==soon,"once, also after a new start");
  check(!said.join(' ').contains("private-name")&&!said.join(' ').contains("sleep")&&!said.join(' ').contains("home-server")&&!said.join(' ').contains("GoreeCloud"),"no names in any of them");
  for(const auto &k:Notes::kinds())n.choose(k,false);
  fixture::write(p.state+"/receipts-ask.jsonl","x\n");o.refresh();check(said.last().startsWith("The receipts can’t be trusted")&&loud,"broken receipts are always told");
  check(n.others()=="none"&&sent.isEmpty(),"nothing goes to other devices by itself");
  n.lookForSender("/usr/bin/true");check(n.others()=="off","the sender is there, and off");
  n.connectOthers();check(n.others()=="off"&&!n.trouble().isEmpty()&&sent.size()==1,"a refused test does not connect");
  answer=0;n.connectOthers();check(n.others()=="on"&&n.trouble().isEmpty(),"a test that arrived does");
  n.disconnectOthers();check(n.others()=="off","and it can be ended");
 }
 aiTest();
 { QTemporaryDir d;Owner o(fixture::computer(d.path(),true));o.refresh();check(o.permissions().isEmpty()&&!o.stopped()&&o.receiptState()=="none"&&o.trouble().isEmpty(),"a computer without Commander"); }
 qInfo().noquote()<<all-bad<<"of"<<all<<"passed";
 return bad?1:0;
}
