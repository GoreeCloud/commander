#include "inventory.h"
#include <QCoreApplication>
#include <QDebug>
#include <QTemporaryDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonArray>
int main(int argc,char**argv){
 QCoreApplication app(argc,argv);Inventory i;int count=0,fail=0;
 auto check=[&](bool ok,const char* label){++count;if(!ok){++fail;qCritical()<<label;}else qInfo()<<"PASS"<<label;};
 const auto now=QDateTime::fromString("2026-12-18T00:00:00.000Z",Qt::ISODateWithMs);
 const QByteArray valid=R"([{"name":"Example","platform":"Linux","health":"healthy","observedAt":"2026-12-17T23:59:00.000Z"}])";
 check(i.importBytes(valid,now)&&i.total()==1,"valid");
 check(!i.importBytes("{",now)&&i.total()==1,"invalid JSON retains prior");
 check(!i.importBytes("{}",now),"wrong root");
 check(!i.importBytes("[{}]",now),"missing fields");
 check(!i.importBytes(QByteArray(65537,' '),now),"size bound");
 auto bad=valid;bad.replace("healthy","bad");check(!i.importBytes(bad,now),"invalid health");
 bad=valid;bad.replace("Linux","OtherOS");check(!i.importBytes(bad,now),"invalid platform");
 bad=valid;bad.replace("2026-12-17T23:59:00.000Z","2026-12-18T00:00:01.000Z");check(!i.importBytes(bad,now),"future time");
 bad=valid;bad.replace("2026-12-17","2026-02-30");check(!i.importBytes(bad,now),"invalid date");
 bad=valid;bad.replace("Example"," Example");check(!i.importBytes(bad,now),"whitespace name");
 check(!i.importBytes("["+valid.mid(1,valid.size()-2)+","+valid.mid(1,valid.size()-2)+"]",now),"duplicate");
 check(Inventory::effectiveStatus({{"observedAt","2026-12-17T00:00:00.000Z"},{"health","healthy"}},now)=="stale","stale boundary");
 i.loadDemo();check(i.total()==3,"demo");
 check(i.counts().value("healthy").toInt()==1&&i.counts().value("degraded").toInt()==1&&i.counts().value("stale").toInt()==1&&i.counts().value("offline").toInt()==0,"freshness summary");
 i.setFilter("android","all");check(i.rows().size()==1,"search");
 check(i.counts().value("healthy").toInt()==1&&i.counts().value("stale").toInt()==1,"summary independent of search");

 i.setFilter("","stale");check(i.rows().size()==1,"status filter");
 check(i.rows().first().toMap().value("health").toString()=="offline"&&i.rows().first().toMap().value("status").toString()=="stale","stale observation preserves reported health");
 i.clear();check(i.total()==0&&i.rows().isEmpty(),"clear");
 check(i.counts().value("stale").toInt()==0&&i.counts().value("healthy").toInt()==0,"summary resets on clear");
 QTemporaryDir fixture;
 check(fixture.isValid(),"temporary test directory");
 if(!fixture.isValid())return 2;
 const auto local=fixture.filePath("inventory.json");
 auto write=[&](const QString &path,const QByteArray &bytes){QFile file(path);return file.open(QIODevice::WriteOnly)&&file.write(bytes)==bytes.size();};
 QJsonObject record{{"name","<b>Example</b>"},{"platform","Linux"},{"health","healthy"},{"observedAt",QDateTime::currentDateTimeUtc().addSecs(-10).toString(Qt::ISODateWithMs)}};
 check(write(local,QJsonDocument(QJsonArray{record}).toJson()),"valid fixture written");
 i.setFilter("","all");i.importFile(QUrl::fromLocalFile(local));
 check(i.total()==1&&i.rows().first().toMap().value("name").toString()=="<b>Example</b>","local file import literal name");
 auto retained=[&](){return i.total()==1&&i.notice().contains("Previous records retained.");};
 i.importFile(QUrl("https://example.invalid/inventory.json"));check(retained(),"non-local URL rejected");
 i.importFile(QUrl::fromLocalFile(fixture.path()));check(retained(),"directory rejected");
 i.importFile(QUrl::fromLocalFile(fixture.filePath("absent.json")));check(retained(),"missing file rejected");
 const auto link=fixture.filePath("linked.json");
 check(QFile::link(local,link),"synthetic symbolic link created");
 i.importFile(QUrl::fromLocalFile(link));check(retained(),"symbolic link rejected");
 check(write(local,QByteArray(65537,' ')),"oversized fixture written");
 i.importFile(QUrl::fromLocalFile(local));check(retained(),"oversized file rejected");
 check(write(local,"{"),"malformed fixture written");
 i.importFile(QUrl::fromLocalFile(local));check(retained(),"malformed file retains previous");
 QJsonArray many;for(int n=0;n<101;n++){auto item=record;item["name"]=QString("Example %1").arg(n);many.append(item);}
 check(!i.importBytes(QJsonDocument(many).toJson(),QDateTime::currentDateTimeUtc())&&i.total()==1,"record count bound");
 check(write(local,"[]"),"empty fixture written");
 i.importFile(QUrl::fromLocalFile(local));check(i.total()==0,"empty file inventory");
 qInfo()<<count-fail<<"/"<<count;return fail?1:0;
}