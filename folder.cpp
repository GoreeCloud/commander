#include "folder.h"
#include <QDir>
#include <QDirListing>
#include <QElapsedTimer>
#include <QFileInfo>
#include <unistd.h>

const SecretNames &secretNames(){
 static const SecretNames all{
  {".ssh",".gnupg",".aws",".azure",".kube",".docker",".netrc",".pgpass",".npmrc",".pypirc",".git-credentials",".password-store",".vault-token",".mozilla",".env",".envrc",".bash_history",".zsh_history",".python_history","keyrings","shadow","gshadow","secrets"},
  {".env.","id_rsa","id_ed25519","id_ecdsa","credentials"},
  {".pem",".key",".p12",".pfx",".kdbx",".jks",".keystore",".age",".gpg",".ovpn",".env"}};
 return all;
}
bool looksSecret(const QString &text){
 const QString name=text.toLower();const auto &all=secretNames();
 if(all.names.contains(name))return true;
 for(const auto &s:all.starts)if(name.startsWith(s))return true;
 for(const auto &s:all.ends)if(name.endsWith(s))return true;
 return false;
}

Folder lookAtFolder(const QString &given,const QStringList &ownFolders){
 constexpr int most=20000;
 Folder f;
 const QFileInfo info(given);
 const QString real=info.canonicalFilePath();
 const auto no=[&](const QString &why){f.why=why;return f;};
 if(given.isEmpty()||real.isEmpty()||!info.isDir())return no("Choose a folder that is there.");
 // A link could be pointed somewhere else later.
 if(real!=QDir::cleanPath(given))return no("This is a shortcut to another folder. Choose the real one.");
 const auto parts=real.split('/',Qt::SkipEmptyParts);
 const QString home=QFileInfo(QDir::homePath()).canonicalFilePath();
 if(parts.isEmpty()||home==real||home.startsWith(real+'/'))return no("This folder holds your settings and passwords too. Choose one inside it.");
 for(const auto &top:{"/proc","/sys","/dev","/etc","/usr","/boot","/root"})if(real==top||real.startsWith(QString(top)+'/'))return no("This folder belongs to the system.");
 for(const auto &p:parts){
  if(looksSecret(p))return no("Commander never shares this folder, because its name looks like a secret.");
  if(p.startsWith('.'))return no("Hidden folders hold settings. Commander does not share them from here.");
  for(const QChar c:p)if(c.category()==QChar::Other_Control||c.category()==QChar::Other_Format||c.category()==QChar::Separator_Line||c.category()==QChar::Separator_Paragraph)return no("Its name has characters that nobody can see.");
 }
 for(const auto &own:ownFolders){
  const QString o=QFileInfo(own).canonicalFilePath();
  if(!o.isEmpty()&&(o==real||o.startsWith(real+'/')||real.startsWith(o+'/')))return no("Commander keeps its own lists there. Choose another folder.");
 }
 if(info.ownerId()!=geteuid())return no("This folder does not belong to your account.");
 QElapsedTimer clock;clock.start();
 QStringList open{real};
 while(!open.isEmpty()&&!f.more){
  for(const auto &e:QDirListing(open.takeLast(),QDirListing::IteratorFlag::IncludeHidden)){
   if(looksSecret(e.fileName())){++f.hidden;continue;}
   if(e.isSymLink())continue;
   if(e.isDir())open<<e.filePath();else ++f.files;
   if(f.files+f.hidden>most||open.size()>most||clock.elapsed()>1500){f.more=true;break;}
  }
 }
 f.path=real;f.good=true;
 return f;
}
