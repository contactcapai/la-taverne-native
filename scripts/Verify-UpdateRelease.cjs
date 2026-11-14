// Offline verification of a prepared native release and its embedded updater.
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const root = path.resolve(__dirname, '..');
const version = process.argv[2] || '0.4.1';
if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error('Invalid version');
const releaseDir = path.join(root, 'distribution-native', version);
const manifest = JSON.parse(fs.readFileSync(path.join(releaseDir, 'native.json'), 'utf8'));
const publicBytes = Buffer.from(fs.readFileSync(path.join(root, 'distribution-native/public-key.txt'), 'utf8').trim(), 'base64');
if (publicBytes.length !== 32) throw new Error('Invalid public key length');
const publicKey = crypto.createPublicKey({
    key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), publicBytes]),
    format: 'der', type: 'spki',
});
if (!crypto.verify(null, Buffer.from(manifest.payload, 'utf8'), publicKey, Buffer.from(manifest.signature, 'base64'))) {
    throw new Error('Invalid release signature');
}
const release = JSON.parse(manifest.payload);
const client = fs.readFileSync(path.join(releaseDir, `la-taverne-native-${version}.exe`));
const digest = crypto.createHash('sha256').update(client).digest('hex');
if (release.version !== version || release.target !== 'windows-x86_64' || release.size !== client.length || release.sha256 !== digest) {
    throw new Error('Release metadata or digest mismatch');
}
const endpoint = 'https://taverne-native.esportdessacres.fr';
if (release.url !== `${endpoint}/updates/la-taverne-native-${version}.exe`) throw new Error('Wrong update URL');
for (const value of [endpoint, `${endpoint}/updates/native.json`, publicBytes.toString('base64')]) {
    if (!client.includes(Buffer.from(value))) throw new Error('Missing embedded production channel');
}
const helper = fs.readFileSync(path.join(root, 'assets/update-helper/taverne-update-helper.exe'));
if (!client.includes(helper)) throw new Error('Client is missing its embedded update helper');
const repair = fs.readFileSync(path.join(releaseDir, `reparer-maj-taverne-${version}.exe`));
if (!repair.includes(helper)) throw new Error('Repair tool is missing its embedded update helper');
const packagedHelper = fs.readFileSync(path.join(root, `dist/La-Taverne-Native-${version}/taverne-update-helper.exe`));
if (!packagedHelper.equals(helper)) throw new Error('Portable helper differs from embedded helper');
console.log(JSON.stringify({version, signature: true, productionChannel: true, embeddedHelper: true, repairTool: true, size: client.length, sha256: digest}, null, 2));
