package com.cca.remote.model

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RemoteStore
import com.cca.remote.kit.ServerRef

/**
 * 界面背后的那一头（ios/App/Model/Backend.swift）：真的（kit 的 RemoteClient，连服务器）或者演示（DemoBackend，不联网）。
 * 除了 peers、deviceName、link 都是阻塞的（联网、算密钥）：AppModel 在 Dispatchers.IO 上调；link 只是建好，start 以后在后台接
 */
interface Backend {
    val isDemo: Boolean

    /** 配对时告诉电脑这台手机叫什么（改了只影响以后的配对） */
    var deviceName: String

    fun peers(): List<Peer>

    fun list(): List<PeerListing>

    /** 没成是 kit 的 RemoteFailure（code 是原因） */
    fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer

    fun unpair(peer: Peer): Boolean

    /** 这台手机在这台服务器上的指纹（电脑那头 cca remote peers 看得到同一个） */
    fun fingerprint(server: ServerRef): String?

    /** 接入一个会话（终端那一页头一次排好版时）：会话说了只让看的照只看接 */
    fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink
}

class LiveBackend(store: RemoteStore, deviceName: String) : Backend {
    val client = RemoteClient(store, deviceName)

    override val isDemo: Boolean get() = false

    override var deviceName: String
        get() = client.deviceName
        set(v) {
            client.deviceName = v
        }

    override fun peers(): List<Peer> = client.peers()

    override fun list(): List<PeerListing> = client.list()

    override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer = client.pair(invite, progress)

    override fun unpair(peer: Peer): Boolean = client.unpair(peer)

    override fun fingerprint(server: ServerRef): String? = client.fingerprint(server)

    override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
        AttachmentLink(Attachment(client, peer, session.sid, cols, rows, readOnly || session.info.viewOnly, fresh))
}
