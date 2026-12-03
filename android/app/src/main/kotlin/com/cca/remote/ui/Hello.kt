package com.cca.remote.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import com.cca.remote.R

/** 第一阶段的那一页：图标（启动器上的那两层，照它裁出中间看得见的那块）、名字、版本 */
@Composable
fun Hello(version: String) {
    Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
        Column(
            Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Box(Modifier.size(112.dp).clip(RoundedCornerShape(26.dp)), contentAlignment = Alignment.Center) {
                // 自适应图标的每一层是 108，看得见的是中间的 72：画成 112 * 108 / 72 = 168，裁到 112
                val layer = Modifier.requiredSize(168.dp)
                Image(painterResource(R.drawable.ic_launcher_background), contentDescription = null, modifier = layer)
                Image(painterResource(R.drawable.ic_launcher_foreground), contentDescription = null, modifier = layer)
            }
            Spacer(Modifier.height(20.dp))
            Text("cca", style = MaterialTheme.typography.headlineMedium, color = MaterialTheme.colorScheme.onBackground)
            Spacer(Modifier.height(6.dp))
            Text("版本 $version", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
