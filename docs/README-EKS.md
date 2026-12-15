# Running APerf on EKS/Kubernetes

This guide explains how to run APerf on Amazon EKS (Elastic Kubernetes Service) or any Kubernetes cluster to collect performance metrics without requiring SSH access to the Kubernetes nodes.

## Requirements
1. Verify AWS credentials are configured:
   ```bash
   aws sts get-caller-identity
   ```
2. Install [kubectl](https://kubernetes.io/docs/tasks/tools/install-kubectl-linux/). Then connect `kubectl` to your EKS cluster by following [this instruction](https://docs.aws.amazon.com/eks/latest/userguide/create-kubeconfig.html). To verify that `kubectl` is connected to your EKS cluster, run:
   ```bash
   kubectl get nodes
   ```

## Installation

You can install `kubectl-aperf` as a kubectl plugin to run it as `kubectl aperf`. This is the recommended approach for regular use.

### Option 1: Install with Krew

If you use [Krew](https://krew.sigs.k8s.io/), the kubectl plugin manager, install the plugin from the Krew index:

```bash
kubectl krew install aperf
```

To update to the latest release:

```bash
kubectl krew upgrade aperf
```

### Option 2: Install manually

Download the `kubectl-aperf` script and install it to your PATH:

```bash
sudo cp kubectl-aperf /usr/local/bin/
sudo chmod +x /usr/local/bin/kubectl-aperf
```

Verify the installation with either option:

```bash
kubectl plugin list
kubectl aperf --help
```

**Note**: If you prefer not to install it as a plugin or don't have sudo access, you can run the script directly using `./kubectl-aperf` instead of `kubectl aperf` in all the examples below.

## Instructions

### Step 1: Identify Target Node

Find a target Kubernetes node where you want to collect APerf metrics:

```bash
# List all pods with their nodes to identify a target node
kubectl get pods -A -o wide
```

Example node name: `ip-10-0-120-104.us-west-2.compute.internal` or `i-02a3f32795d5d95c2`

### Step 2: Start APerf Collection

Use the `kubectl aperf` plugin to run APerf on the selected node. By default, it uses the latest official APerf image available at https://gallery.ecr.aws/aperf/aperf. To use your own APerf image, refer to the [instructions below](#optional-use-your-own-aperf-image).

```bash
kubectl aperf \
  --node="ip-10-0-120-104.us-west-2.compute.internal" 
```

##### Script Parameters

- `--node`: Target Kubernetes node name
- `--aperf_image`: ECR image URI (optional, default: `public.ecr.aws/aperf/aperf:latest`)
- `--aperf_options`: APerf command options (optional, default: ``)
- `--namespace`: Kubernetes namespace (optional, default: `default`)
- `--cpu-request`: CPU request for the pod (optional, default: `10m`)
- `--memory-request`: Memory request for the pod (optional, default: `64Mi`)
- `--cpu-limit`: CPU limit for the pod (optional, default: `4.0`)
- `--memory-limit`: Memory limit for the pod (optional, default: `4Gi`)

##### Example with Custom Options

```bash
# Run APerf for 60 seconds with profiling enabled
kubectl aperf \
  --node="ip-10-0-120-104.us-west-2.compute.internal" \
  --aperf_options="-p 60 --profile" \
  --namespace="aperf"
```

#### Example with Custom Resource Limits

```bash
# Run APerf with custom CPU and memory settings
kubectl aperf \
  --node="ip-10-0-120-104.us-west-2.compute.internal" \
  --cpu-request="2.0" \
  --memory-request="2Gi" \
  --cpu-limit="8.0" \
  --memory-limit="8Gi"
```

### Step 3: Collect Results

The `kubectl aperf` plugin will automatically run the following steps:

1. **Pod Deployment**: Deploy a privileged pod on the specified node
2. **APerf Record**: Runs APerf record inside the pod with the specified options
3. **APerf Report**: Runs APerf report generation inside the pod
4. **File Transfer**: Copies the generated report from the pod to your local machine
5. **Cleanup**: Removes the pod after successful completion

The APerf report will be downloaded as a compressed tarball file with a timestamp in the format `aperf_record_YYYYMMDD-HHMMSS.tar.gz` (e.g., `aperf_record_20260302-143022.tar.gz`).

Example of correct output execution of the plugin:
```bash
$ kubectl aperf --namespace=aperf --node ip-10-0-120-104.us-west-2.compute.internal --aperf_options="-p 30 --profile"

Tageted node instance type...   m6g.8xlarge
Check namespace security policy...   Namespace 'aperf' has 'privileged' policy - privileged pods allowed.
Resource usage for pods on ip-10-0-120-104.us-west-2.compute.internal:
NAMESPACE     NAME                                            CPU(cores)   MEMORY(bytes)
kube-system   aws-node-fddbt                                  3m           58Mi
kube-system   ebs-csi-node-dgjl9                              1m           31Mi
kube-system   kube-proxy-ct4n5                                1m           15Mi
mongodb       mongodb-5bd6669d6b-kmn4w                        723m         1636Mi
mongodb       mongodb-ycsb                                    303m         616Mi
postgresql    cassandra-db8f77cc8-mq6kh                       2545m        34613Mi
postgresql    cassandra-server                                1057m        1033Mi
postgresql    pg-deployment-7d775cdcdd-s76bg                  15735m       17085Mi
postgresql    pg-postgresql-client                            2866m        2Mi

Created pod configuration for node: ip-10-0-120-104.us-west-2.compute.internal
Deploying pod to Kubernetes...  pod/aperf-pod-ip-10-0-120-104-us-west-2-compute-internal created
Waiting for pod to start...  pod/aperf-pod-ip-10-0-120-104-us-west-2-compute-internal condition met
Starting program logs...

Starting Aperf recording execution...
Run: /usr/bin/aperf record -r aperf_record -p 30 --profile
[2025-06-26T20:30:08Z INFO  aperf::record] Starting Data collection...
[2025-06-26T20:30:08Z INFO  aperf::record] Preparing data collectors...
[2025-06-26T20:30:49Z INFO  aperf::record] Collecting data...
[2025-06-26T20:31:37Z INFO  aperf::data::flamegraphs] Creating flamegraph...
[2025-06-26T20:31:50Z INFO  aperf::record] Data collection complete.
[2025-06-26T20:31:54Z INFO  aperf] Data collected in aperf_record/, archived in aperf_record.tar.gz
APerf record completed

Starting Aperf report generation...
Run: /usr/bin/aperf report -r aperf_record -n aperf_record_report
[2025-06-26T20:31:54Z INFO  aperf::report] Creating APerf report...
[2025-06-26T20:32:01Z INFO  aperf::report] Generating aperf_record_report.tar.gz
APerf report generation completed

Waiting for files to be copied...
Aperf completed. Copying files from pod aperf-pod-ip-10-0-120-104-us-west-2-compute-internal...
Deleting pod to clean up resources...  pod "aperf-pod-ip-10-0-120-104-us-west-2-compute-internal" deleted
Files copied to aperf_record_20260302-133204.tar.gz
Done!
```

## (Optional) Use your own APerf image
If you have your own version of APerf to be used with the cluster, you can build a custom image and push it to a public ECR repo.

### Step 1: Create ECR Repository

First, create an Amazon ECR repository that holds the APerf image.

To create the repository through CLI, ensure that you have [aws cli](https://aws.amazon.com/cli/) and the `jq` command installed, and then execute the below commands:

```bash
# Optional: Set your AWS region if needed
# export AWS_REGION="us-west-2"

# Optional: Set AWS profile if needed
# export AWS_PROFILE="your-profile-name"

# Create ECR repository
aws ecr create-repository --repository-name aperf --region $AWS_REGION

# Get ECR repository URL
APERF_ECR_REPO=$(aws ecr describe-repositories --repository-names aperf --region $AWS_REGION | jq -r '.repositories[0].repositoryUri')
echo "ECR Repository URL: $APERF_ECR_REPO"
```

Alternatively, you can create the repository through AWS console following [this instruction](https://docs.aws.amazon.com/AmazonECR/latest/public/public-repository-create.html).

### Step 2: Build and Push APerf Container Image

To build your own image, you need to have Docker installed.

Login to ECR first by running the below commands. If you created the repository with other methods, manually set the `$APERF_ECR_REPO` variable first.

```bash
# Authenticate with ECR
aws ecr get-login-password --region $AWS_REGION | docker login --username AWS --password-stdin $APERF_ECR_REPO
```

Change directory to the root of your local APerf repository, build the multi-architecture APerf container image, and push it to ECR:

```bash
# Build and push multi-architecture image (supports both AMD64 and ARM64)
docker buildx build --push --platform linux/amd64,linux/arm64 -t ${APERF_ECR_REPO}:latest -f ./Dockerfile .
```

**Note**: If you don't have `docker buildx` configured for multi-platform builds, you can build for your specific architecture:

```bash
docker build -t ${APERF_ECR_REPO}:latest -f ./Dockerfile .
docker push ${APERF_ECR_REPO}:latest
```

Your APerf containerized image should now be available on the ECR registry.

### Step 3: Use the custom image

Now you can use the `kubectl aperf` plugin with the custom APerf image:

```bash
kubectl aperf \
  --aperf_image="${APERF_ECR_REPO}:latest" \
  --node="ip-10-0-120-104.us-west-2.compute.internal" 
```

## Running on Karpenter-managed Clusters

When using [Karpenter](https://karpenter.sh/) as your node autoscaler, be aware that Karpenter provisions nodes based on the aggregated resource requests of pending (unscheduled) pods. Since the aperf pod is created *after* the application pod is already running, Karpenter does not account for it when sizing the node. This means the node may not have enough allocatable capacity for the aperf pod's resource requests.

The `kubectl-aperf` script performs a pre-flight capacity check before creating the pod. It compares the node's allocatable resources against the sum of all existing pod requests to verify there is room for the aperf pod. If the node is too constrained, the script will exit with an error and suggest running with zero requests:

```bash
kubectl aperf --node=<NODE_NAME> --cpu-request=0 --memory-request=0
```

Running with zero requests sets the pod's [QoS class](https://kubernetes.io/docs/concepts/workloads/pods/pod-qos/) to `BestEffort`, making it the first candidate for eviction if the node runs low on resources during recording. The default non-zero requests (`10m` CPU, `64Mi` memory) place the pod in the `Burstable` QoS class, which is less likely to be evicted.

## Security Considerations

- The APerf pod runs with privileged access to collect all system-level metrics
- The pod has access in read-only mode to the host's `/boot` directory and processes PIDs
- Ensure your cluster's security policies allow privileged pods if required
- The pod is automatically cleaned up after execution


## Java Profiling on EKS

APerf supports profiling Java applications running in Kubernetes using [async-profiler](https://github.com/async-profiler/async-profiler). However, because APerf runs in a separate pod from your Java application, it needs a way to communicate and share profiling data with the target JVM processes.

### Why a Shared Volume is Required

When profiling Java applications in Kubernetes:
- APerf runs in its own privileged pod on the host
- Your Java application runs in a separate pod
- async-profiler needs to attach to the JVM process and write profiling data to a location accessible by both pods
- A shared `hostPath` volume mounted on both pods enables this communication

### Step 1: Configure Your Java Application

Modify your Java application's Deployment or Pod specification to include a shared volume mounted at `/tmp/aperf`:

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: your-java-app
  namespace: your-namespace
spec:
  replicas: 1
  selector:
    matchLabels:
      app: your-java-app
  template:
    metadata:
      labels:
        app: your-java-app
    spec:
      containers:
      - name: java-container
        image: your-java-image:latest
        # Your existing container configuration...

        # APerf shared volume settings
        volumeMounts:
        - name: aperf-shared
          mountPath: /tmp/aperf
      volumes:
      - name: aperf-shared
        hostPath:
          path: /tmp/aperf
          type: DirectoryOrCreate
```

**Important**: Apply this configuration and restart your Java application pods:

```bash
kubectl apply -f your-java-app-deployment.yaml
kubectl rollout status deployment/your-java-app -n your-namespace
```

### Step 2: Run APerf with Java Profiling

Once the shared volume is configured on your Java application, run the `kubectl aperf` plugin with the `--profile-java` option:

```bash
kubectl aperf \
  --aperf_image="${APERF_ECRREPO}:latest" \
  --node="i-0b69f09011ee404c2" \
  --aperf_options="-p 30 --profile --profile-java"
```

**Note**: The `--node` parameter should match the node where your Java application pod is running.

### Troubleshooting

**Common Issues:**

1. **"No Java processes found"**: Ensure your Java application pod has the shared volume mounted and is running on the same node specified in the `--node` parameter

2. **Permission denied errors**: Verify that both pods have appropriate permissions to read/write to `/tmp/aperf` on the host

3. **Profile data not collected**: Confirm your Java application is actively running and processing requests during the profiling period

4. **Shared volume not mounted correctly**: If you see the following error in the APerf logs, it means the shared volume is not properly configured:
   ```
   /tmp/aperf/async-profiler/bin/../lib/libasyncProfiler.so was not loaded.
   /tmp/aperf/async-profiler/bin/../lib/libasyncProfiler.so: cannot open shared object file: No such file or directory
   ```
   **Solution**: Verify that your Java application pod has the `/tmp/aperf` volume mounted correctly. Re-apply the deployment configuration from Step 1 and ensure the pods are restarted
